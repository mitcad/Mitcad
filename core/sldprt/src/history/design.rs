// SPDX-License-Identifier: MIT
//! A configuration's feature tree as the import's dump IR
//! (`mitcad_dump::Dump`, `core/import/SCHEMA.md`, mitcad#2930), which
//! `mitcad-import` replays as it replays an `.f3d` design:
//!
//! - each sketch whose placement was read, with its points, lines, arcs
//!   and circles (cm, as the dump's units);
//! - extrusions (adding or cutting, blind to their first dimension) and
//!   revolutions (their angle), each on the profile of the sketch right
//!   before it;
//! - holes, fillets and chamfers (their edges from the stored bodies,
//!   [`super::edges`]), mirrors of features ([`mirror`]), and linear and
//!   circular patterns of the features before them ([`pattern`]);
//! - the other modelling features by their type only.
//!
//! [`Design::replayable`] tells whether every modelling feature was
//! translated: the import replays the history only then, and keeps it
//! only when its result is the stored bodies.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::archive::{self, Node};
use super::bodies::{self, Bodies};
use super::extents;
use super::mirror;
use super::pattern;
use super::sketch::{self, Curve, Sketch};

/// How a node of the tree comes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A sketch.
    Sketch,
    Extrude,
    Revolve,
    Hole,
    /// A modelling feature that is not translated yet (its type).
    Other(&'static str),
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Sketch => "sketch",
            Kind::Extrude => "extrude",
            Kind::Revolve => "revolve",
            Kind::Hole => "hole",
            Kind::Other(t) => t,
        }
    }
}

/// A modelling node of the tree, for the report.
#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    pub name: String,
    pub kind: Kind,
    /// Its translation, when there is one.
    pub translated: bool,
    /// What is missing or was left out, in words.
    pub notes: Vec<String>,
}

/// A configuration's history as read.
#[derive(Debug, Clone)]
pub struct Design {
    pub dump: Value,
    pub features: Vec<Feature>,
    /// The timeline index of the last item that changes bodies.
    pub last_modelling_item: Option<i64>,
    /// The timeline index of the imported body the history starts from
    /// (a `BaseFeature`: the bodies the part's imported feature keeps).
    pub base_item: Option<i64>,
    /// The features suppressed in the configuration
    /// (`archive::suppressed`), by name: they change no stored body, so
    /// one not translated is left out of the history rather than keeping
    /// it from being replayed.
    pub suppressed: Vec<String>,
    /// The pictures placed in sketches (`moSketchBitmap_c`), which the
    /// history leaves out.
    pub pictures: usize,
}

impl Design {
    /// Whether every modelling feature was translated and there is one.
    pub fn replayable(&self) -> bool {
        self.last_modelling_item.is_some()
            && self
                .features
                .iter()
                .filter(|f| f.kind != Kind::Sketch)
                .all(|f| f.translated || self.suppressed.contains(&f.name))
    }

    /// Whether the history holds sketches and no feature that makes or
    /// changes a body, each of its other features (construction planes)
    /// translated: a layout part, whose sketches are the whole design
    /// (mitcad#2930: parts of a drawn outline or a traced picture, which
    /// keep no body).
    /// Every sketch must be read whole, each with a curve, and the part
    /// hold no picture: nothing else checks them (a part with bodies
    /// shows a sketch's gaps in its bodies).
    pub fn sketches_only(&self) -> bool {
        let sketches: Vec<&Value> = self.dump["timeline"]["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i["objectType"] == "Sketch")
            .collect();
        self.last_modelling_item.is_none()
            && self.modelling_items() == 0
            && self.pictures == 0
            && !sketches.is_empty()
            && sketches.iter().all(|s| {
                s["detail"]["curves"]
                    .as_array()
                    .is_some_and(|c| !c.is_empty())
            })
            && self
                .features
                .iter()
                .filter(|f| f.kind == Kind::Sketch)
                .all(|f| f.translated && f.notes.is_empty())
            && self
                .features
                .iter()
                .filter(|f| f.kind != Kind::Sketch)
                .all(|f| f.translated || self.suppressed.contains(&f.name))
    }

    /// The timeline items that make or change bodies (not sketches or
    /// construction planes).
    pub fn modelling_items(&self) -> usize {
        self.dump["timeline"]["items"]
            .as_array()
            .map_or(0, |items| {
                items
                    .iter()
                    .filter(|i| {
                        i["objectType"] != "Sketch" && i["objectType"] != "ConstructionPlane"
                    })
                    .count()
            })
    }

    /// Gives each feature that is not translated an item of its own on the
    /// timeline, right after the feature before it, with its name, its kind
    /// and why (`props.notTranslated`): the replay keeps its place with a
    /// placeholder (Preserve Parametric History, mitcad#7372). A feature
    /// suppressed in the file is left out as always. The items' indices
    /// stay, as other items name them; the new ones follow the last.
    pub fn keep_places(&mut self) {
        let Some(items) = self.dump["timeline"]["items"].as_array_mut() else {
            return;
        };
        let mut index = items
            .iter()
            .filter_map(|i| i["index"].as_i64())
            .max()
            .map_or(0, |last| last + 1);
        let mut at = 0;
        for f in &self.features {
            if f.translated {
                // (A feature may be a sketch and an item of its name.)
                if let Some(own) = items
                    .iter()
                    .skip(at)
                    .rposition(|i| i["name"] == json!(f.name))
                {
                    at += own + 1;
                }
                continue;
            }
            if self.suppressed.contains(&f.name) {
                continue;
            }
            let why = if f.notes.is_empty() {
                format!("{}: not translated yet", f.kind.name())
            } else {
                f.notes.join("; ")
            };
            items.insert(
                at,
                json!({"index": index, "name": f.name, "objectType": f.kind.name(),
                       "props": {"notTranslated": why}}),
            );
            index += 1;
            at += 1;
        }
        let count = items.len();
        self.dump["timeline"]["count"] = json!(count);
    }

    /// Features by kind: (read, translated).
    pub fn counts(&self) -> BTreeMap<&'static str, (usize, usize)> {
        let mut out = BTreeMap::new();
        for f in &self.features {
            let e = out.entry(f.kind.name()).or_insert((0, 0));
            e.0 += 1;
            e.1 += usize::from(f.translated);
        }
        out
    }
}

/// Classes of tree nodes that change no body: folders, the origin and its
/// planes, reference geometry, annotations, attributes, cosmetic threads,
/// sketch pictures and 3D sketches (read where a feature names one), equations
/// and materials, and the dimensions and parameters inside features.
fn passive(class: &str) -> bool {
    super::sheet::passive(class)
        || class.ends_with("Folder_c")
        // The lights a model stream's tree keeps (`moAmbientLight_c`,
        // `moDirectionLight_c`; mitcad#5441).
        || class.ends_with("Light_c")
        || archive::annotation(class)
        || class.ends_with("Dim_c")
        || class.ends_with("Parameter_c")
        || matches!(
            class,
            "moDetailCabinet_c"
                | "moOriginProfileFeature_c"
                | "moRefPlane_c"
                | "moRefAxis_c"
                | "moRefPoint_c"
                | "moCoordSys_c"
                | "moNoteData_c"
                | "moAttribute_c"
                | "moAttributeDef_c"
                | "moCosmeticThread_c"
                | "moSketchBitmap_c"
                | "mo3DProfileFeature_c"
                | archive::REFERENCE_GEOMETRY
                | "moDimText_c"
                | "moFavoriteHandle_c"
                | "moDerivedCosmeticThread_c"
        )
}

/// The dump's type of a modelling class that is not translated yet.
fn other_kind(class: &str) -> &'static str {
    match class {
        "Fillet_c" | "VarFillet_c" => "fillet",
        "Chamfer_c" => "chamfer",
        "moHoleWzd_c" => "hole",
        "moShell_c" => "shell",
        "moLPattern_c" => "linear pattern",
        "moCirPattern_c" => "circular pattern",
        "moMirrorPattern_c" | "moMirrorSolid_c" => "mirror",
        "moDraft_c" => "draft",
        "moPLine_c" => "split line",
        "moRib_c" => "rib",
        "moBaseBody_c" => "imported body",
        "moSweep_c" | "moSweepCut_c" => "sweep",
        "moBlend_c" | "moBlendCut_c" => "loft",
        "moSheetMetal_c" | "moSMBaseFlange_c" | "moEdgeFlange_c" | "moFlattenBends_c" => {
            "sheet metal"
        }
        "moExtruThin_c" | "moBossThin_c" | "moCutThin_c" => "thin extrusion",
        "moEmboss_c" => "wrap",
        "moMoveCopyBody_c" | "moDeleteBody_c" | "moCombineBodies_c" | "moMoveFace_c" => {
            "body operation"
        }
        "moSavedExtBody_c" => "body of another part",
        // A sketched bend of sheet metal (mitcad#5923).
        "moSM3dBend_c" => "sketched bend",
        // (mitcad#6547)
        "moSurfCut_c" => "surface cut",
        "moScale_c" => "scale",
        "moTrimRefSurface_c" => "surface trim",
        "moExtendRefSurface_c" => "surface extension",
        "moExtruRefSurface_c" => "surface extrusion",
        "moNetBlend_c" | "moNetBlendCut_c" => "boundary",
        _ => "other feature",
    }
}

const CM: f64 = 100.0;

fn cm2(p: sketch::Point) -> [f64; 3] {
    [p.x * CM, p.y * CM, 0.0]
}

/// An ellipse, or the arc of one from the point `start` counter-clockwise to
/// `end`, in the dump's form: exactly, not as the spline the reader follows
/// it with (mitcad#6526).
fn ellipse_curve(s: &Sketch, e: &sketch::Ellipse, id: &str, start: usize, end: usize) -> Value {
    let mut geometry = json!({"type": "Ellipse3D", "center": cm2(s.points[e.center]),
        "normal": [0.0, 0.0, 1.0], "majorAxis": [e.major[0], e.major[1], 0.0],
        "majorRadius": e.radii[0] * CM, "minorRadius": e.radii[1] * CM});
    let center = format!("p{}", e.center);
    if e.whole {
        return json!({"id": id, "type": "SketchEllipse", "centerSketchPoint": center,
            "geometry": geometry});
    }
    let c = s.points[e.center];
    let angle = |k: usize| {
        let (x, y) = (s.points[k].x - c.x, s.points[k].y - c.y);
        ((y * e.major[0] - x * e.major[1]) / e.radii[1])
            .atan2((x * e.major[0] + y * e.major[1]) / e.radii[0])
    };
    let (from, mut to) = (angle(start), angle(end));
    while to <= from {
        to += std::f64::consts::TAU;
    }
    geometry["type"] = json!("EllipticalArc3D");
    geometry["startAngle"] = json!(from);
    geometry["endAngle"] = json!(to);
    json!({"id": id, "type": "SketchEllipticalArc", "centerSketchPoint": center,
        "startSketchPoint": format!("p{start}"), "endSketchPoint": format!("p{end}"),
        "geometry": geometry})
}

/// A sketch's detail in the dump's form (`SCHEMA.md` §5.3).
fn sketch_detail(name: &str, s: &Sketch, frame: &sketch::Frame) -> Value {
    let points: Vec<Value> = s
        .points
        .iter()
        .enumerate()
        .map(|(i, p)| json!({"id": format!("p{i}"), "xyz": cm2(*p)}))
        .collect();
    let pid = |i: usize| format!("p{i}");
    let curves: Vec<Value> = s
        .curves
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let id = format!("c{i}");
            let mut curve = match *c {
                Curve::Line { start, end } => json!({"id": id, "type": "SketchLine",
                    "startSketchPoint": pid(start), "endSketchPoint": pid(end),
                    "geometry": {"type": "Line3D", "startPoint": cm2(s.points[start]),
                                 "endPoint": cm2(s.points[end])}}),
                Curve::Circle { center, seam } => {
                    let r = (s.points[seam].x - s.points[center].x)
                        .hypot(s.points[seam].y - s.points[center].y)
                        * CM;
                    json!({"id": id, "type": "SketchCircle",
                        "centerSketchPoint": pid(center), "radius": r,
                        "geometry": {"type": "Circle3D", "center": cm2(s.points[center]),
                                     "normal": [0.0, 0.0, 1.0], "radius": r}})
                }
                Curve::Spline { start, end, index } => {
                    match s.ellipses.iter().find(|e| e.spline == index) {
                        Some(e) => ellipse_curve(s, e, &id, start, end),
                        None => {
                            let sp = &s.splines[index];
                            let poles: Vec<[f64; 3]> = sp.poles.iter().map(|p| cm2(*p)).collect();
                            json!({"id": id, "type": "SketchFittedSpline",
                                "startSketchPoint": pid(start), "endSketchPoint": pid(end),
                                "geometry": {"type": "NurbsCurve3D", "nurbs": {
                                    "degree": sp.degree, "controlPoints": poles,
                                    "knots": sp.knots,
                                    "isRational": false, "isPeriodic": false}}})
                        }
                    }
                }
                Curve::Arc { start, end, center } => {
                    let c = s.points[center];
                    let angle = |p: sketch::Point| (p.y - c.y).atan2(p.x - c.x);
                    let a0 = angle(s.points[start]);
                    let mut a1 = angle(s.points[end]);
                    while a1 <= a0 {
                        a1 += std::f64::consts::TAU;
                    }
                    let r = (s.points[start].x - c.x).hypot(s.points[start].y - c.y) * CM;
                    json!({"id": id, "type": "SketchArc",
                        "centerSketchPoint": pid(center), "startSketchPoint": pid(start),
                        "endSketchPoint": pid(end), "radius": r,
                        "geometry": {"type": "Arc3D", "center": cm2(c),
                            "normal": [0.0, 0.0, 1.0], "referenceVector": [1.0, 0.0, 0.0],
                            "radius": r, "startAngle": a0, "endAngle": a1}})
                }
            };
            // Centre lines bound no profile in the file (MitCad's centre
            // lines do): construction geometry.
            if s.construction.get(i) == Some(&true) {
                curve["isConstruction"] = json!(true);
            }
            // A plane's or axis's line projected into the sketch, or a curve
            // converted from a model edge or another sketch's curve: a
            // reference curve, which stays where its reference is
            // (mitcad#5448, mitcad#5533).
            if s.projected.get(i) == Some(&true) {
                curve["isReference"] = json!(true);
            }
            curve
        })
        .collect();
    let (x, y, z) = (frame.axis(0), frame.axis(1), frame.axis(2));
    let o = frame.origin.map(|v| v * CM);
    let m = json!([
        [x[0], y[0], z[0], o[0]],
        [x[1], y[1], z[1], o[1]],
        [x[2], y[2], z[2], o[2]],
        [0.0, 0.0, 0.0, 1.0]
    ]);
    let mut detail = json!({
        "name": name,
        "model_frame": {"origin": o, "x_axis": x, "y_axis": y, "z_axis": z,
                        "sketch_to_model": m},
        "origin": o,
        "xDirection": x,
        "yDirection": y,
        "points": points,
        "curves": curves,
        "constraints": [],
        "dimensions": [],
        "counts": {"points": s.points.len(), "curves": s.curves.len(),
                   "constraints": 0, "dimensions": 0},
    });
    // A sketch on an origin plane names it.
    let unit = |v: [f64; 3], i: usize| (v[i].abs() - 1.0).abs() < 1e-9;
    if let Some(plane) = [(2, "XY"), (1, "XZ"), (0, "YZ")]
        .into_iter()
        .find(|&(i, _)| unit(z, i) && o[i].abs() < 1e-9)
        .map(|(_, p)| p)
    {
        detail["referencePlane"] = json!({"kind": "construction_plane",
            "name": format!("{plane} Plane"), "origin": plane, "timeline_index": null});
    }
    if !s.texts.is_empty() {
        detail["texts"] = Value::Array(
            s.texts
                .iter()
                .enumerate()
                .map(|(k, t)| text_detail(k, t))
                .collect(),
        );
    }
    detail
}

/// A sketch's text's id in the dump (an emboss names the texts whose
/// letters it takes).
fn text_id(k: usize) -> String {
    format!("text{k}")
}

/// The values an outline's piece goes farthest to along one axis, from its
/// control points' `ys`: its ends', and a quadratic's where it turns. Its
/// control point can lie off the curve *(NIST's FTC 7: 2.2 µm below its `D`,
/// mitcad#6526)*.
fn reach(ys: &[f64]) -> Vec<f64> {
    let &[a, c, b] = ys else {
        return ys.to_vec();
    };
    let mut out = vec![a, b];
    let bend = a - 2.0 * c + b;
    if bend != 0.0 {
        let t = (a - c) / bend;
        if 0.0 < t && t < 1.0 {
            out.push(a + t * (c - a));
        }
    }
    out
}

/// A sketch text as the dump's (cm): its string, font, height, the first
/// pen as its position, the angle its characters follow on, and the
/// outlines the file keeps as its glyphs, each character's from its pen
/// with its advance to the next pen (mitcad#2930), laid out from the pens
/// (`penAligned`). The height is the character format's capitals' height,
/// else the tallest outline's top, or, where the pens stand at the letters'
/// tops, the tallest outline from its foot to its top (NIST's FTC 7: a `D`
/// 18.45 mm high, its outline 2.9 to 21.3 mm below its pen; mitcad#6526).
fn text_detail(k: usize, t: &super::text::Text) -> Value {
    // The outlines are offsets in the sketch's axes from each pen: in the
    // text's frame (along the pens, and that turned a quarter
    // anticlockwise) every point lands where the file has it, whichever way
    // the pens run *(the private corpus: a wheel's text along -y, its
    // letters' height along +x)*.
    // A mirrored text's outlines are reflected along its pens.
    let dir = t.direction();
    let up = [-dir[1], dir[0]];
    let mirror = if t.mirrored { -1.0 } else { 1.0 };
    let framed = |p: [f64; 2]| {
        [
            mirror * (p[0] * dir[0] + p[1] * dir[1]) * CM,
            (p[0] * up[0] + p[1] * up[1]) * CM,
        ]
    };
    let height = t.height.unwrap_or_else(|| {
        // Each character's outline from its foot to its top.
        let spans: Vec<(f64, f64)> = t
            .glyphs
            .iter()
            .map(|contours| {
                contours
                    .iter()
                    .flatten()
                    .flat_map(|piece| {
                        let ys: Vec<f64> = piece.iter().map(|p| framed(*p)[1] / CM).collect();
                        reach(&ys)
                    })
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| {
                        (lo.min(y), hi.max(y))
                    })
            })
            .collect();
        let top = spans.iter().fold(0.0_f64, |h, &(_, hi)| h.max(hi));
        if top > 1e-6 {
            top
        } else {
            spans.iter().fold(0.0_f64, |h, &(lo, hi)| h.max(hi - lo))
        }
    });
    let glyphs: Vec<Value> = t
        .glyphs
        .iter()
        .zip(t.advances())
        .enumerate()
        .map(|(i, (contours, advance))| {
            let contours: Vec<Vec<Vec<[f64; 2]>>> = contours
                .iter()
                .map(|c| {
                    c.iter()
                        .map(|piece| piece.iter().map(|p| framed(*p)).collect())
                        .collect()
                })
                .collect();
            let mut g = json!({"advance": advance * CM, "contours": contours});
            // Each of the file's curves one edge (one side face of a solid
            // made from it), where one gives several pieces.
            if let Some(edges) = t.edges.get(i)
                && edges.iter().flatten().any(|&n| n > 1)
            {
                g["edges"] = json!(edges);
            }
            g
        })
        .collect();
    let pen = t.pens.first().copied().unwrap_or([0.0, 0.0]);
    let mut v = json!({"id": text_id(k), "text": t.text, "height": height * CM,
        "position": [pen[0] * CM, pen[1] * CM, 0.0], "angle": dir[1].atan2(dir[0]),
        "glyphs": glyphs, "penAligned": true,
        // The file's own layout (its widths and spacing): its outlines stand
        // for the font where it is installed too (a wheel's text in an
        // installed font came out half as long again in it).
        "glyphsAsDrawn": true});
    if let Some(font) = &t.font {
        v["fontName"] = json!(font);
    }
    v
}

/// The texts without a font of their own (no character format) in the
/// document's font ([`super::text::document_font`]), so that their stored
/// outlines stand for it where it is not installed.
pub fn texts_in_font(dump: &mut Value, font: &str) {
    for item in dump["timeline"]["items"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        for t in item["detail"]["texts"].as_array_mut().into_iter().flatten() {
            if t.get("fontName").is_none() {
                t["fontName"] = json!(font);
            }
        }
    }
}

/// The sketch a node is an instance of: `Sketch2<3>` names the instance of
/// `Sketch2` under a later feature that uses the sketch too.
fn shared_instance(name: &str) -> Option<&str> {
    let inner = name.strip_suffix('>')?;
    let open = inner.rfind('<')?;
    let digits = &inner[open + 1..];
    (open > 0 && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| &inner[..open])
}

/// A sketch's area as the replay's decoded profile loops
/// (`_f3d_profile_loops`, `core/import-replay/src/profiles.rs`): one
/// profile whose one loop lists every curve that is not construction
/// geometry, whole; the replay selects the sketch's regions inside them by
/// the even-odd rule. Without it the replay chooses among the regions the
/// sketch's curves bound with the edges of the face it lies on, and a cut
/// whose rectangle lies along a face's edges took the face's whole area
/// (mitcad#2930).
fn profile_loops(s: &Sketch) -> Value {
    let curves: Vec<Value> = (0..s.curves.len())
        .filter(|&k| s.construction.get(k) != Some(&true))
        .map(|k| json!({"id": format!("c{k}"), "primary": k, "secondary": 0, "piece": 0, "pieces": 1}))
        .collect();
    json!([{"loops": [{"outer": true, "curves": curves}], "children": []}])
}

/// The K-factor of the sheet metal node before node `i`: its `D2`, a
/// scaler parameter (`moScalerParameter_c`) between 0 and 1 *(the owner's
/// assemblies of 7.12.2026: 0.38 on four parts' sheet metal, beside the
/// thickness and radius)*; None where not so.
fn sheet_k_factor(nodes: &[Node], i: usize, stream: &[u8]) -> Option<f64> {
    let j = (0..i)
        .rev()
        .find(|&j| nodes[j].class.as_deref().is_some_and(super::sheet::passive))?;
    nodes[j + 1..i]
        .iter()
        .take_while(|n| n.is_dimension_name())
        .find(|n| n.name == "D2" && n.class.as_deref() == Some("moScalerParameter_c"))
        .and_then(|n| archive::dimension_value(stream, n))
        .filter(|k| *k > 0.0 && *k <= 1.0)
}

/// The dimension values of the sheet metal node before node `i`.
fn sheet_dimensions(nodes: &[Node], i: usize, stream: &[u8]) -> Vec<f64> {
    let Some(j) = (0..i)
        .rev()
        .find(|&j| nodes[j].class.as_deref().is_some_and(super::sheet::passive))
    else {
        return Vec::new();
    };
    nodes[j + 1..i]
        .iter()
        .take_while(|n| n.is_dimension_name())
        .filter_map(|n| archive::dimension_value(stream, n))
        .collect()
}

/// The node after a base flange's own parameters (`from` its node or its
/// last bend's): the next feature of the tree, a node with a feature id
/// whose code has bit 30 set (`0x40000000`, `0xc0000000`), past its
/// dimensions and the nodes of no feature id between (a node named by a
/// GUID right after the flange keeps its width, `D2`) *(the private corpus:
/// two parts' base flanges, 32 and 88 mm wide; mitcad#5489)*.
fn flange_span_end(nodes: &[Node], from: usize) -> Option<usize> {
    (from + 1..nodes.len()).find(|&j| {
        let n = &nodes[j];
        !n.is_dimension_name() && n.id != u32::MAX && n.code & 0x4000_0000 != 0
    })
}

/// The feature ids of the given nodes.
fn bends_ids(nodes: &[Node], bends: &[usize], stream: &[u8]) -> Vec<u32> {
    bends
        .iter()
        .filter_map(|&b| archive::u32_at(stream, nodes[b].end + 8))
        .collect()
}

/// The dimension nodes between a node and the next modelling node.
fn dimensions(nodes: &[Node], from: usize, to: usize) -> Vec<&Node> {
    nodes[from + 1..to]
        .iter()
        .filter(|n| n.is_dimension_name())
        .collect()
}

/// A revolution's axis: the sketch line its line reference names, as the
/// curve's position in the sketch. The reference is a line handle in the
/// revolution's span: a class tag (`0x80..`), the u16 place of the line
/// among the sketch's line records (from 0), `ff ff ff ff`, `00 00 00 00`
/// *(seen: a centre line or a profile edge on five files whose stored
/// axis geometry or volume tells, NIST's FTC 11 among them)*. The first handle
/// that names a line of the sketch is taken.
fn axis_line(d: &[u8], start: usize, end: usize, line_ids: &[Option<u32>]) -> Option<usize> {
    let end = end.min(d.len());
    (start + 2..end.saturating_sub(10)).find_map(|q| {
        let tagged = (0x80..=0x8f).contains(&d[q - 1]);
        let tail = d.get(q + 2..q + 10) == Some(&[0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0][..]);
        if !(tagged && tail) {
            return None;
        }
        let id = u32::from(archive::u16_at(d, q)?) + 1;
        line_ids.iter().position(|l| *l == Some(id))
    })
}

/// Whether a revolution short of a full turn turns its profile against its
/// sketch's normal (`frame`): its start face, the stored planar face in the
/// sketch's plane its own feature (`feature`) made (else, where none keeps
/// its name, every stored planar face in that plane), faces away from the
/// material, so an outward normal along the sketch's normal is a turn
/// against it. None where no such face is, or they face both ways (a half
/// turn ends in the sketch's plane too) *(the private corpus: a cylinder
/// revolved 359.5 degrees, its gap on the other side of the sketch's plane
/// than a turn towards the normal leaves it, mitcad#5444)*.
fn revolve_against_normal(
    frame: &sketch::Frame,
    faces: &[super::faces::StoredFace],
    feature: u32,
) -> Option<bool> {
    let n = frame.axis(2);
    let in_plane = |f: &&super::faces::StoredFace| {
        f.plane.is_some_and(|(p, normal)| {
            let w: [f64; 3] = std::array::from_fn(|i| p[i] - frame.origin[i]);
            dot3(normal, n).abs() > 1.0 - 1e-9 && dot3(w, n).abs() <= 1e-5
        })
    };
    let named = |f: &&super::faces::StoredFace| {
        f.ids
            .iter()
            .any(|id| id.get(1) == Some(&i64::from(feature)))
    };
    let mut starts: Vec<&super::faces::StoredFace> =
        faces.iter().filter(in_plane).filter(named).collect();
    if starts.is_empty() {
        starts = faces.iter().filter(in_plane).collect();
    }
    let along: Vec<bool> = starts
        .iter()
        .filter_map(|f| f.plane.map(|(_, normal)| dot3(normal, n) > 0.0))
        .collect();
    let first = *along.first()?;
    along.iter().all(|a| *a == first).then_some(first)
}

/// A revolution's axis where its record does not give it among its
/// sketch's lines ([`axis_line`]): the line of the sketch (by its index)
/// that lies on the axis the stored cylinders and cones its own feature
/// made (named by `feature`) all share (metres, within the import's
/// 0.01 mm) *(the private corpus: six revolutions whose axis, a line of
/// their sketch, the record does not name as `axis_line` reads it)*. The
/// sketch's own lines go before a plane's or axis's line projected into it
/// (mitcad#5448).
fn axis_by_stored_faces(
    s: &Sketch,
    frame: &sketch::Frame,
    faces: &[super::faces::StoredFace],
    feature: u32,
) -> Option<usize> {
    const TOL: f64 = 1e-5;
    let cones: Vec<super::faces::Cone> = faces
        .iter()
        .filter(|f| f.ids.iter().any(|n| n.get(1) == Some(&i64::from(feature))))
        .filter_map(|f| f.cone)
        .collect();
    let (first, rest) = cones.split_first()?;
    let off_axis = |p: [f64; 3]| {
        let w: [f64; 3] = std::array::from_fn(|i| p[i] - first.origin[i]);
        let along = dot3(w, first.axis);
        (dot3(w, w) - along * along).max(0.0).sqrt()
    };
    // One axis: every face's about it.
    if !rest
        .iter()
        .all(|c| dot3(c.axis, first.axis).abs() > 1.0 - 1e-9 && off_axis(c.origin) < TOL)
    {
        return None;
    }
    let at = |p: usize| -> Option<[f64; 3]> {
        let q = s.points.get(p)?;
        Some(std::array::from_fn(|r| {
            frame.rotation[r][0] * q.x + frame.rotation[r][1] * q.y + frame.origin[r]
        }))
    };
    let on = |c: &Curve| match *c {
        Curve::Line { start, end } => match (at(start), at(end)) {
            (Some(a), Some(b)) => {
                off_axis(a) < TOL && off_axis(b) < TOL && {
                    let d: [f64; 3] = std::array::from_fn(|i| b[i] - a[i]);
                    dot3(d, d).sqrt() > TOL
                }
            }
            _ => false,
        },
        _ => false,
    };
    // The sketch's own lines first, then a plane's or axis's projected one
    // (mitcad#5448).
    let projected = |k: usize| s.projected.get(k) == Some(&true);
    let on_axis: Vec<usize> = (0..s.curves.len()).filter(|&k| on(&s.curves[k])).collect();
    on_axis
        .iter()
        .copied()
        .find(|&k| !projected(k))
        .or_else(|| on_axis.first().copied())
}

/// The sketch a feature's curve reference names (`moGeneralCurveRef_w`
/// with a `moCompProfile_c`: a split's tool, a boundary's curves), from
/// `from` to `to`: the sketch's feature id and stamp, eight zero bytes,
/// then a u32 0x65 *(the private corpus: a splice part's split by its
/// fifth sketch, `7a 00 00 00`, a stamp, zeros, `65 00 00 00`; the owner's
/// test set's boundaries name their sketches so)*. The feature id, where
/// one of `known` (the decoded sketches' feature ids) is named.
fn sketch_curve_ref(stream: &[u8], from: usize, to: usize, known: &[u32]) -> Option<u32> {
    let to = to.min(stream.len());
    (from..to.saturating_sub(20)).find_map(|q| {
        let feature = archive::u32_at(stream, q)?;
        (known.contains(&feature)
            && stream.get(q + 8..q + 16)?.iter().all(|&b| b == 0)
            && archive::u32_at(stream, q + 16)? == 0x65)
            .then_some(feature)
    })
}

/// The sketch point an extrusion's end condition up to a vertex names
/// (`moPointRef_w`), from `at` (the end condition) to `end`: the feature
/// id of the sketch, the sketch's stamp, the point's class tag (a u16 with
/// its high bit set) and its number among the sketch's points (a u16),
/// then `ff ff ff ff` and a u32 0 *(the private corpus: a stop's and a
/// tool's extrusions up to a point of a sketch, `31 00 00 00`, a stamp,
/// `2d 81 02 00`: the sketch with feature id 49, its point 2; a line of
/// the sketch names its end points by the same tag and number)*. The
/// feature id and the point's number, where one of `known` (the decoded
/// sketches' feature ids) is named.
fn sketch_point_ref(stream: &[u8], at: usize, end: usize, known: &[u32]) -> Option<(u32, usize)> {
    let end = end.min(stream.len());
    (at..end.saturating_sub(24)).find_map(|q| {
        let feature = archive::u32_at(stream, q)?;
        let class = archive::u16_at(stream, q + 8)?;
        let point = archive::u16_at(stream, q + 10)?;
        (known.contains(&feature)
            && class >= 0x8000
            && archive::u32_at(stream, q + 12)? == u32::MAX
            && archive::u32_at(stream, q + 16)? == 0)
            .then_some((feature, usize::from(point)))
    })
}

/// Whether an addition (feature id `feature`) made a body of its own in
/// the file rather than joining the bodies before it, for one whose lists
/// of bodies are not read ([`super::bodies`]): every stored body holding a face
/// it made (a face's id attribute names its feature second) holds no face
/// of the additions before it (`earlier`), while some stored body holds
/// one of theirs *(the private corpus: a welder frame's two bodies, a
/// boss's seven faces on a body of their own beside the frame's)*. False
/// where the stored faces keep no ids.
fn own_body(feature: u32, earlier: &[u32], bodies: &[StoredBody]) -> bool {
    let names = |b: &StoredBody, f: u32| b.ids.iter().any(|id| id.get(1) == Some(&i64::from(f)));
    let mine: Vec<&StoredBody> = bodies.iter().filter(|b| names(b, feature)).collect();
    !mine.is_empty()
        && earlier.iter().any(|&e| bodies.iter().any(|b| names(b, e)))
        && mine.iter().all(|b| !earlier.iter().any(|&e| names(b, e)))
}

/// The lists of bodies the features of the items made and took
/// ([`super::bodies`]), by the items' places; none for a suppressed one,
/// which changes no body.
fn body_lists(stream: &[u8], nodes: &[Node], items: &[usize]) -> Bodies {
    let of = |(k, &i): (usize, &usize)| {
        let node = nodes.get(i)?;
        if archive::suppressed(stream, node) {
            return None;
        }
        let end = items
            .get(k + 1)
            .and_then(|&n| nodes.get(n))
            .map_or(stream.len(), |n| n.start);
        let kind = match node.class.as_deref() {
            Some("moBaseBody_c") => bodies::Kind::Other,
            Some("moMirrorSolid_c") => bodies::Kind::Mirror,
            Some("moCombineBodies_c") => bodies::Kind::Combine,
            _ => bodies::Kind::Shape,
        };
        Some((kind, bodies::read(stream, node.end, end)?))
    };
    Bodies::new(items.iter().enumerate().map(of).collect())
}

/// Bodies as the dump's references, by the items that began them (`placed`:
/// the items' timeline indices by their places). None where the timeline has
/// one of them in another body: its item does not make bodies of its own.
fn bodies_began(
    began: &[bodies::Began],
    placed: &[(usize, Option<i64>)],
    timeline: &[Value],
) -> Option<Vec<Value>> {
    let mut found: Vec<(i64, usize)> = began
        .iter()
        .map(|&(place, which)| {
            let index = placed.iter().find(|(p, _)| *p == place)?.1?;
            let item = timeline
                .iter()
                .find(|t| t["index"].as_i64() == Some(index))?;
            let detail = &item["detail"];
            let own = detail["operation"] == "NewBodyFeatureOperation"
                || (item["objectType"] == "MirrorFeature"
                    && detail["patternEntityType"] == "BodiesPatternType"
                    && detail["isCombine"] == false);
            own.then_some((index, which))
        })
        .collect::<Option<_>>()?;
    let mut seen = Vec::new();
    found.retain(|b| {
        let new = !seen.contains(b);
        seen.push(*b);
        new
    });
    Some(
        found
            .into_iter()
            .map(|(producer, which)| {
                json!({"kind": "body", "objectType": "BRepBody",
                       "_f3d": {"producer": producer, "body_index": which}})
            })
            .collect(),
    )
}

/// An addition that joins the bodies before it makes a body of its own
/// where it touches none of them: so the file does, and a later addition
/// that touches both makes them one. Which of the two it is only the replay
/// sees (`_join_or_new_body`), where the addition's lists of bodies are not
/// read ([`super::bodies`]); those say it of the file's own sizes.
fn body_of_its_own_apart(detail: &mut Value) {
    if detail["operation"] == "JoinFeatureOperation" {
        detail["_join_or_new_body"] = json!(true);
    }
}

/// An extrusion's end condition: blind.
const BLIND: u16 = 0;
/// Through all.
const THROUGH_ALL: u16 = 1;
/// Mid-plane: its depth in all, half on each side.
const MID_PLANE: u16 = 6;
/// Up to a surface (a face of the bodies).
const UP_TO_SURFACE: u16 = 4;
/// Up to an offset from a face: it ends its depth (`D1`) short of the face
/// its first face record names, towards its start *(the private corpus: 3
/// cuts, each one's stored bottom face 0.5, 0.5 and 5.08 mm short of the
/// named face, the depth it keeps)*.
const OFFSET_FROM_SURFACE: u16 = 5;
/// Up to a vertex: a point of a sketch (`moPointRef_w`,
/// [`sketch_point_ref`]) or of the bodies.
const UP_TO_VERTEX: u16 = 3;
/// Through all both ways from the sketch *(the private corpus: 6 cuts,
/// their stored walls running both ways from the sketch to the body's
/// surface without a bottom; the depth they keep is not used)*.
const THROUGH_ALL_BOTH: u16 = 9;
/// Up to the next face the profile meets *(the private corpus: 8
/// extrusions of the 241 parts with patterns, none with a depth; a cut's
/// direction as a through-all one's)*.
const UP_TO_NEXT: u16 = 2;

/// The note of a feature that changed nothing in the file.
const UNCHANGED: &str =
    "it changed nothing in the stored bodies (it failed in the file): it comes in suppressed";

/// The health the timeline gives an item that failed in the file (it
/// changed nothing in the stored bodies, mitcad#2929): the replay keeps its
/// definition suppressed where it does not build.
pub(crate) const FAILED_IN_FILE: &str = "ErrorFeatureHealthState";

/// The face an extrusion's end condition goes up to: the face the first
/// face record after the end condition (at `at`) names (its first entry),
/// as the dump's face fingerprint (cm): a point inside the stored planar
/// face and its plane *(the private corpus: the record after a type-4 end
/// condition names a face of an earlier feature)*. A face later features
/// took away whole: where one of the extrusions before it (`extruded`) made
/// it, by its sketch ([`super::made_faces`], mitcad#6526).
fn target_face(
    stream: &[u8],
    at: usize,
    end: usize,
    stored: &StoredFaces,
    extruded: &[super::made_faces::Extruded],
) -> Option<Value> {
    let (faces, surface_points) = (&stored.faces[..], &stored.surface_points[..]);
    let (imported, imported_points) = (&stored.imported_faces[..], &stored.imported_points[..]);
    let (imported_at, imported_bodies) = (&stored.imported_at[..], &stored.imported_bodies[..]);
    let trace = std::env::var_os("MITCAD_IMPORT_TRACE").is_some();
    let Some(key) = super::faces::faces_named(stream, at, end)
        .into_iter()
        .next()
    else {
        if trace {
            eprintln!("sldprt: its end condition names no face");
        }
        return None;
    };
    let mut named = super::faces::named(&key, faces);
    // A face of the imported bodies the history starts from that a later
    // feature covered, so the final bodies lack it (mitcad#2930: a tool's
    // bosses up to its imported body's faces): its plane there, the replay
    // has it when the extrusion comes.
    if named.is_empty() {
        named = super::faces::named(&key, imported);
    }
    if trace {
        eprintln!(
            "sldprt: its end condition's face {key:?}: {} stored faces named",
            named.len()
        );
        // (Where none is: the stored faces whose names give its feature,
        // with their names and planes.)
        if named.is_empty() {
            for (which, list) in [("final", faces), ("imported", imported)] {
                for f in list {
                    if f.ids
                        .iter()
                        .any(|id| id.get(1) == Some(&i64::from(key.feature)))
                    {
                        eprintln!(
                            "sldprt:   a {which} face of its feature: ids {:?}, plane {:?}",
                            f.ids, f.plane
                        );
                    }
                }
            }
        }
    }
    let cm = |v: [f64; 3]| v.map(|x| x * CM);
    if let Some(face) = named.iter().find(|f| f.plane.is_some()) {
        let (origin, normal) = face.plane?;
        let point = super::faces::inner_point(face)?;
        return Some(
            json!({"kind": "face", "objectType": "BRepFace", "point_on_face": cm(point),
            "geometry": {"type": "Plane", "origin": cm(origin), "normal": normal}}),
        );
    }
    if named.is_empty()
        && let Some(face) = super::made_faces::made_face(&key, extruded, faces)
    {
        return Some(
            json!({"kind": "face", "objectType": "BRepFace", "point_on_face": cm(face.point),
            "geometry": {"type": "Plane", "origin": cm(face.point), "normal": face.normal}}),
        );
    }
    // A curved face (a revolution's sphere, torus or cone): a point inside
    // it and its surface's kind *(NIST FTC 6: an extrusion up to a face of
    // a revolution)*.
    if trace {
        let kinds: Vec<&str> = named
            .iter()
            .filter_map(|f| {
                let at = |list: &[super::faces::StoredFace],
                          points: &[(&'static str, Option<[f64; 3]>)]| {
                    list.iter()
                        .position(|g| std::ptr::eq(g, *f))
                        .and_then(|k| points.get(k))
                        .map(|p| p.0)
                };
                at(faces, surface_points).or_else(|| at(imported, imported_points))
            })
            .collect();
        eprintln!("sldprt: its end condition's face's surfaces: {kinds:?}");
    }
    let (kind, inside) = named.iter().find_map(|f| {
        let point = |list: &[super::faces::StoredFace],
                     points: &[(&'static str, Option<[f64; 3]>)]| {
            let k = list.iter().position(|g| std::ptr::eq(g, *f))?;
            match points.get(k) {
                Some((kind, Some(p))) => Some((*kind, *p)),
                _ => None,
            }
        };
        point(faces, surface_points)
            .or_else(|| point(imported, imported_points))
            .or_else(|| {
                // A B-spline face: its point now.
                let spline = |list: &[super::faces::StoredFace],
                              at: &[(usize, usize)],
                              bodies: &[mitcad_asm::brep::Body]| {
                    let k = list.iter().position(|g| std::ptr::eq(g, *f))?;
                    let &(b, face) = at.get(k)?;
                    super::faces::spline_point(bodies.get(b)?, face)
                };
                spline(faces, &stored.final_at, &stored.final_bodies)
                    .or_else(|| spline(imported, imported_at, imported_bodies))
                    .map(|p| ("bspline", p))
            })
    })?;
    if trace {
        eprintln!("sldprt: its end condition's face is a {kind}");
    }
    let surface = match kind {
        "cylinder" => "Cylinder",
        "cone" => "Cone",
        "sphere" => "Sphere",
        "torus" => "Torus",
        // An imported body's free-form face (mitcad#2930).
        "bspline" => "BSplineSurface",
        _ => return None,
    };
    Some(
        json!({"kind": "face", "objectType": "BRepFace", "point_on_face": cm(inside),
        "geometry": {"type": surface}}),
    )
}

/// Whether the two bytes before `q` are a class tag (`0x8000` and the
/// class's index): any index but 0, not a class declaration's `ff ff` nor
/// a string's `ff fe` *(the private corpus: a large multi-configuration
/// part whose end condition class tag is 0x99ef, its 22 extrusions not
/// read while the tag's high byte was taken to be 0x80 to 0x8f)*. Not the
/// end of a sketch entity's header (`… ff ff 00 00 80 bf`, the float
/// -1.0) *(the private corpus: a cut whose span holds such a header before
/// zeros, its `80 bf` taken for the stream's end condition tag, read blind
/// without a depth)*.
fn class_tag(d: &[u8], q: usize) -> bool {
    const ENTITY_HEADER_END: [u8; 6] = [0xff, 0xff, 0x00, 0x00, 0x80, 0xbf];
    q >= 2 && {
        let tag = u16::from_le_bytes([d[q - 2], d[q - 1]]);
        tag & 0x8000 != 0
            && !matches!(tag, 0x8000 | 0xfffe | 0xffff)
            && q.checked_sub(6).and_then(|a| d.get(a..q)) != Some(&ENTITY_HEADER_END[..])
    }
}

/// A revolution's end condition type (`moRevEndSpec_c`): the first object
/// in `start..end` laid out so: its class tag (a reference `0x80..`, or
/// the declaration ending `moRevEndSpec_c`), u32 1, 8 zero bytes, the u16
/// type, 14 zero bytes, then a double; the type 0 one direction, 6
/// mid-plane (the angle split evenly on both sides of the sketch) *(the
/// owner's assemblies of 7.12.2026: a seat brace's torus segment, type 6,
/// its stored body symmetric about its sketch's plane; type 0 on the
/// corpus' other revolutions seen)*.
fn revolve_type(d: &[u8], start: usize, end: usize) -> Option<u16> {
    let end = end.min(d.len());
    let zero = |a: usize, b: usize| d.get(a..b).is_some_and(|s| s.iter().all(|&x| x == 0));
    (start.max(14)..end.saturating_sub(36)).find_map(|q| {
        let tagged = &d[q - 14..q] == b"moRevEndSpec_c" || class_tag(d, q);
        (tagged
            && d[q..q + 4] == [1, 0, 0, 0]
            && zero(q + 4, q + 12)
            && zero(q + 14, q + 28)
            && archive::f64_at(d, q + 28).is_some_and(|v| v.is_finite() && v > 0.0))
        .then(|| archive::u16_at(d, q + 12))
        .flatten()
    })
}

/// An extrusion's end condition (its first side): the type and whether it
/// goes against the sketch's normal. The object, the first in the
/// extrusion's span laid out so: its class tag (a reference `0x80..`, or
/// the declaration ending `moEndSpec_c`), u16 0, u32 0 or 1, u32 0, u16
/// reversed, u32 0, u16 type, 6 zero bytes *(the private corpus: 2988 of
/// 3606 extrusions; type 0 on 2824, 1 on 53 cuts, 6 on 25; the reversed
/// flag set on 156, every first extrusion with it going against the
/// normal by its stored box centre on NIST's models)*.
///
/// The declared one (after its class name, in the span of the stream's
/// first extrusion) comes first. Then, where the stream's end conditions
/// refer to their class by one tag
/// (`tag`, [`end_condition_tag`]), an object of that tag laid out so up to
/// its type comes first, whatever follows the type: a through-all cut
/// keeps `00 00 01 00 00 00` there, and an object of another class with
/// the full layout can come before it *(the private corpus: 81 parts whose
/// cut read as blind without a depth)*. Otherwise the full layout: the
/// referenced one after ten
/// zero bytes, then any. A shared sketch's extrusion is read in its
/// instance node's span (the caller's `start..end`).
pub(super) fn end_condition(
    d: &[u8],
    start: usize,
    end: usize,
    tag: Option<u16>,
) -> Option<(u16, bool, usize)> {
    let end = end.min(d.len());
    let zero = |a: usize, b: usize| d.get(a..b).is_some_and(|s| s.iter().all(|&x| x == 0));
    let matches = |q: usize| {
        let declared = &d[q - 11..q] == b"moEndSpec_c";
        let tagged = class_tag(d, q) || declared;
        // After its class's declaration it is the end condition, whatever
        // follows its type (a through-all cut's `00 00 01 00 00 00`) *(the
        // private corpus: four copies of a part whose first extrusion, a
        // through-all cut, was not read)*.
        let tail = if declared { q + 20 } else { q + 24 };
        // Its declaration also where the second u32 is 1 (its meaning not
        // known) *(the owner's assemblies of 7.12.2026: a cut up to a face
        // of a part's imported body; mitcad#2930)*.
        let second = if declared { 1 } else { 0 };
        (tagged
            && zero(q, q + 2)
            && d[q + 2] <= 1
            && zero(q + 3, q + 6)
            && d[q + 6] <= second
            && zero(q + 7, q + 10)
            && zero(q + 12, q + 16)
            && zero(q + 18, tail))
        .then(|| {
            let reversed = archive::u16_at(d, q + 10)?;
            let kind = archive::u16_at(d, q + 16)?;
            (reversed <= 1).then_some((kind, reversed == 1, q))
        })
        .flatten()
    };
    let range = start.max(13)..end.saturating_sub(24);
    // The class's declaration in the span (the stream's first extrusion's
    // end condition) before any tag: it is unambiguous *(the private
    // corpus: a part's only extrusion whose span also held a look-alike of
    // a tag, read blind without a depth)*.
    if let Some(found) = range
        .clone()
        .filter(|&q| &d[q - 11..q] == b"moEndSpec_c")
        .find_map(matches)
    {
        return Some(found);
    }
    if let Some(tag) = tag {
        let found = (start.max(2)..end.saturating_sub(24)).find_map(|q| {
            (archive::u16_at(d, q - 2) == Some(tag)
                && zero(q, q + 2)
                && d[q + 2] <= 1
                && zero(q + 3, q + 10)
                && zero(q + 12, q + 16)
                && zero(q + 18, q + 20))
            .then(|| {
                let reversed = archive::u16_at(d, q + 10)?;
                let kind = archive::u16_at(d, q + 16)?;
                (reversed <= 1 && kind <= 10).then_some((kind, reversed == 1, q))
            })
            .flatten()
        });
        if found.is_some() {
            return found;
        }
    }
    // A referenced end condition follows ten zero bytes; other objects can
    // match the layout too (a blind "end condition" before a through-all
    // cut's real one, mitcad#2930): one after the zeros first.
    range
        .clone()
        .filter(|&q| class_tag(d, q) && zero(q - 12, q - 2))
        .find_map(matches)
        .or_else(|| range.clone().find_map(matches))
}

/// The first object in `d[start..end]` laid out as an end condition (a
/// class tag, then as [`end_condition`]'s, whatever follows its type) whose
/// type is neither blind nor mid-plane: an extrusion without a depth read
/// as blind took a look-alike of the stream's end condition class *(the
/// private corpus: a cut whose all-zero object of that class read blind;
/// its end condition, of another tag, through all with the through-all
/// tail, its stored walls running from the sketch to the body's far side
/// without a bottom)*.
pub(super) fn end_condition_not_blind(
    d: &[u8],
    start: usize,
    end: usize,
) -> Option<(u16, bool, usize)> {
    let end = end.min(d.len());
    let zero = |a: usize, b: usize| d.get(a..b).is_some_and(|s| s.iter().all(|&x| x == 0));
    (start.max(1)..end.saturating_sub(24)).find_map(|q| {
        (class_tag(d, q)
            && zero(q, q + 2)
            && d[q + 2] <= 1
            && zero(q + 3, q + 10)
            && zero(q + 12, q + 16)
            && zero(q + 18, q + 20))
        .then(|| {
            let reversed = archive::u16_at(d, q + 10)?;
            let kind = archive::u16_at(d, q + 16)?;
            (reversed <= 1 && (1..=10).contains(&kind) && kind != MID_PLANE).then_some((
                kind,
                reversed == 1,
                q,
            ))
        })
        .flatten()
    })
}

/// A dimension's value record: `ff ff ff ff`, the value (a double), the
/// u32s 8, 16, 1 and 1, then the value again *(the reporter's part of
/// mitcad#5234: each side of its two cuts keeps one after its end
/// condition, the first side's 1.2 mm, its sheet's thickness, and its
/// sheet metal node keeps its thickness and bend radius so; the private
/// corpus: a sheet metal part's cut keeps its `D1` of 10 mm so)*. The
/// first one in `start..end` whose two values agree (within a nanometre):
/// its value (m) and where it starts.
pub(super) fn dimension_record(d: &[u8], start: usize, end: usize) -> Option<(f64, usize)> {
    let end = end.min(d.len());
    (start..end.saturating_sub(35)).find_map(|q| {
        (archive::u32_at(d, q)? == u32::MAX
            && archive::u32_at(d, q + 12)? == 8
            && archive::u32_at(d, q + 16)? == 16
            && archive::u32_at(d, q + 20)? == 1
            && archive::u32_at(d, q + 24)? == 1)
            .then(|| {
                let (shown, value) = (archive::f64_at(d, q + 4)?, archive::f64_at(d, q + 28)?);
                (shown.is_finite() && value.is_finite() && (shown - value).abs() <= 1e-9)
                    .then_some((value, q))
            })
            .flatten()
    })
}

/// The depth of a blind extrusion in a sheet metal part that keeps no
/// depth dimension of its own (no `D1`): linked to the sheet's thickness
/// (`thickness`, m), as its first side's dimension record
/// ([`dimension_record`], the first after its end condition at `at`)
/// shows: that record's value, where it is the thickness (within 0.01 mm).
/// The end condition object itself is the blind one any extrusion has
/// (its u32 after the u16 0 is set on most of them: 1,598 of the private
/// corpus's 1,623 blind cuts with a depth); only the missing `D1` and that
/// record tell the link *(the reporter's part of mitcad#5234: a cut of
/// four holes through its 1.2 mm top wall, from the wall's outer face to
/// its inner one)*.
pub(super) fn linked_depth(d: &[u8], at: usize, end: usize, thickness: f64) -> Option<f64> {
    let (value, _) = dimension_record(d, at, end)?;
    (value > 0.0 && (value - thickness).abs() <= 1e-5).then_some(value)
}

/// The class tag by which a stream's extrusions refer to their end
/// condition: the commonest tag of the objects laid out as an end condition
/// ([`end_condition`]'s full layout) in the extrusions' spans, one per
/// span: the first that follows ten zero bytes (as an end condition does),
/// else the span's first.
fn end_condition_tag(d: &[u8], spans: &[(usize, usize)]) -> Option<u16> {
    let zero = |a: usize, b: usize| d.get(a..b).is_some_and(|s| s.iter().all(|&x| x == 0));
    let laid_out = |q: usize| {
        class_tag(d, q)
            && zero(q, q + 2)
            && d[q + 2] <= 1
            && zero(q + 3, q + 10)
            && zero(q + 12, q + 16)
            && zero(q + 18, q + 24)
    };
    let mut counts: Vec<(u16, usize)> = Vec::new();
    for &(start, end) in spans {
        let end = end.min(d.len());
        let range = start.max(2)..end.saturating_sub(24);
        let at = range
            .clone()
            .find(|&q| q >= 12 && laid_out(q) && zero(q - 12, q - 2))
            .or_else(|| range.clone().find(|&q| laid_out(q)));
        if let Some(t) = at.and_then(|q| archive::u16_at(d, q - 2)) {
            match counts.iter_mut().find(|(c, _)| *c == t) {
                Some((_, n)) => *n += 1,
                None => counts.push((t, 1)),
            }
        }
    }
    counts.into_iter().max_by_key(|&(_, n)| n).map(|(t, _)| t)
}

/// Whether a node belongs to the item before it: a dimension or a
/// parameter (by its name `D<n>`, or by its class: a hole's or a
/// pattern's parameters have other names).
fn subordinate(node: &Node) -> bool {
    node.is_dimension_name()
        || instance_name(&node.name)
        || match node.class.as_deref() {
            Some(c) => c.ends_with("Parameter_c") || c.ends_with("Dim_c"),
            // (Not a feature, which has an id: a cut named `1`.)
            None => archive::parameter_name(&node.name) && node.id == u32::MAX,
        }
}

/// The ids of a feature stream's tree items in the history's order (an
/// id tells when a feature was created, not where it stands).
pub(crate) fn feature_order(stream: &[u8]) -> Vec<u32> {
    archive::nodes(stream)
        .iter()
        .filter(|n| !subordinate(n))
        .map(|n| n.id)
        .collect()
}

/// Whether a name is an instance's (`Sketch3<3>`): a node named so (its
/// class reference open, or tied by the default name to a sketch's) follows an extrusion or a revolution and holds the rest of
/// its data, its end condition and depth among them *(the private corpus:
/// 548 such nodes after extrusions, 4 after revolutions)*.
fn instance_name(name: &str) -> bool {
    name.strip_suffix('>')
        .and_then(|n| n.rsplit_once('<'))
        .is_some_and(|(base, k)| {
            !base.is_empty() && !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit())
        })
}

/// The last sketch read: its timeline index, name, normal and its curves'
/// line numbers.
type LastSketch = (i64, String, [f64; 3], Vec<Option<u32>>);

/// A modelling feature's timeline item, for the patterns that copy it.
#[derive(Debug, Clone)]
struct Made {
    index: i64,
    object_type: &'static str,
    name: String,
    /// Cut extrusions of the same feature before its item (a counterbored
    /// slot's counterbore, `slot_items`): timeline index and name.
    before: Vec<(i64, String)>,
}

/// The modelling features read so far by their feature ids
/// ([`Node::id`]): their items, None where not translated.
type MadeById = BTreeMap<u32, Option<Made>>;

/// The ids of the modelling features read before a pattern that it copies:
/// the face ids in its own span; else the stored faces' ids (a copy's face
/// names the face it copies after its own name); else, in older saves, the
/// face ids the later nodes that use its faces keep (sketches,
/// dimensions).
fn pattern_seed_ids(
    stream: &[u8],
    node: &Node,
    span_end: usize,
    made: &MadeById,
    faces: &[super::faces::StoredFace],
) -> Vec<u32> {
    let known =
        |ids: Vec<u32>| -> Vec<u32> { ids.into_iter().filter(|i| made.contains_key(i)).collect() };
    let mut ids = known(archive::feature_ids_after(
        stream,
        node.id,
        node.end + 12,
        span_end,
    ));
    if ids.is_empty() {
        ids = known(copied_in_stored_faces(node.id, faces));
    }
    if ids.is_empty() {
        ids = known(archive::feature_ids_after(
            stream,
            node.id,
            span_end,
            stream.len(),
        ));
    }
    ids
}

/// A pattern's inputs: the translated features its copied faces come
/// from ([`archive::feature_ids_after`]), as the dump's feature references
/// in timeline order.
fn pattern_inputs(
    stream: &[u8],
    node: &Node,
    span_end: usize,
    made: &MadeById,
    faces: &[super::faces::StoredFace],
    listed: &[i64],
) -> Result<Vec<Value>, String> {
    let mut seeds: Vec<&Made> = Vec::new();
    for id in pattern_seed_ids(stream, node, span_end, made, faces) {
        match made.get(&id) {
            Some(Some(m)) => seeds.push(m),
            Some(None) => return Err("a feature it copies is not translated".to_owned()),
            // Not a modelling feature read before it.
            None => {}
        }
    }
    // No face id tells them (a pattern suppressed in the file made no
    // face): the features its list of object references names
    // ([`listed_features`]).
    if seeds.is_empty() {
        seeds = made
            .values()
            .flatten()
            .filter(|m| listed.contains(&m.index))
            .collect();
    }
    if seeds.is_empty() {
        return Err("the features it copies were not found".to_owned());
    }
    seeds.sort_by_key(|m| m.index);
    seeds.dedup_by_key(|m| m.index);
    Ok(seeds
        .iter()
        .flat_map(|m| {
            m.before
                .iter()
                .map(|(index, name)| {
                    json!({"kind": "feature", "objectType": "ExtrudeFeature", "name": name,
                           "timeline_index": index})
                })
                .chain(std::iter::once(json!({"kind": "feature",
                    "objectType": m.object_type, "name": m.name,
                    "timeline_index": m.index})))
        })
        .collect())
}

/// The timeline items of the features a pattern's data in
/// `stream[from..to]` lists as object references, as a mirror's
/// (`mirror::copied`, [`mirror_detail`]): a class tag, a u16 count, the
/// features' object indices, the tag with a count of 0, each index tied to
/// a feature as a mirror's are *(the private corpus: two turned parts'
/// circular patterns of a cut, suppressed in the file, listing the cut's
/// own index)*. Empty where the list is not read or a feature is not
/// told or not translated.
fn listed_features(
    stream: &[u8],
    nodes: &[Node],
    items: &[usize],
    placed: &[(usize, Option<i64>)],
    from: usize,
    to: usize,
) -> Vec<i64> {
    let Some((seeds, _)) = mirror::copied(stream, from, to) else {
        return Vec::new();
    };
    let known = own_indices(stream, nodes, items);
    let candidates: Vec<mirror::Candidate<Option<i64>>> = placed
        .iter()
        .map(|&(order, item)| mirror::Candidate {
            order,
            index: known.iter().find(|(o, _)| *o == order).map(|(_, v)| *v),
            item,
        })
        .collect();
    mirror::features(&seeds, &known, &candidates)
        .ok()
        .and_then(|found| found.into_iter().collect::<Option<Vec<i64>>>())
        .unwrap_or_default()
}

/// The features whose faces the stored faces a feature `id` made copy: a
/// stored face's id is `kind, feature id, stamp, 0` and its place, and a
/// face a pattern made names after its own name (with the copy's place in
/// the pattern) the face it copies, `kind, feature id, stamp, 0, place`
/// *(NIST FTC 9: every copy of its patterns; the private corpus: the
/// patterns of 13 lab parts whose spans name no copied face)*. Every
/// feature named so, in the order first seen.
fn copied_in_stored_faces(id: u32, faces: &[super::faces::StoredFace]) -> Vec<u32> {
    let mut out = Vec::new();
    for v in faces.iter().flat_map(|f| &f.ids) {
        if v.len() < 8 || v[1] != i64::from(id) || v[3] != 0 {
            continue;
        }
        for m in 4..v.len() - 3 {
            let named = (1..1000).contains(&v[m]) && v[m + 2] > 0xffff && v[m + 3] == 0;
            if let Some(x) = u32::try_from(v[m + 1]).ok().filter(|x| named && *x != id)
                && !out.contains(&x)
            {
                out.push(x);
            }
        }
    }
    out
}

/// Records a modelling node's item (None: not translated) by its id.
fn remember(made: &mut MadeById, node: &Node, item: Option<(i64, &'static str)>) {
    made.insert(
        node.id,
        item.map(|(index, object_type)| Made {
            index,
            object_type,
            name: node.name.clone(),
            before: Vec::new(),
        }),
    );
}

/// The design of a configuration's feature stream.
pub fn design(stream: &[u8], label: &str) -> Design {
    design_with(stream, label, &StoredFaces::default())
}

/// A cylindrical face of the stored bodies (metres): where holes are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cylinder {
    pub origin: [f64; 3],
    pub axis: [f64; 3],
    pub radius: f64,
    /// The ids of the features its face's names give (up to four; none
    /// where the stored bodies do not name their faces).
    pub features: [Option<u32>; 4],
}

/// A planar face of the stored bodies (metres).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
    pub origin: [f64; 3],
    pub normal: [f64; 3],
}

/// Whether a sketch drawn on a face lies beside every stored planar face in
/// its plane when it is placed by `turned`, not one end of its profile
/// curves (a circle's centre) over one, while by `unturned` every one lies
/// over one, within its outline or on it (mitcad#7117: a half disc drawn on a
/// wall of an imported body, on whose walls no curve of it lies either way;
/// the turn put it 90 mm off, past the wall's end).
fn beside_its_face(
    s: &Sketch,
    turned: &sketch::Frame,
    unturned: &sketch::Frame,
    stored: &StoredFaces,
) -> bool {
    let ends: Vec<sketch::Point> = s
        .curves
        .iter()
        .enumerate()
        .filter(|(k, _)| s.construction.get(*k) != Some(&true))
        .flat_map(|(_, c)| match *c {
            Curve::Line { start, end }
            | Curve::Arc { start, end, .. }
            | Curve::Spline { start, end, .. } => vec![start, end],
            Curve::Circle { center, .. } => vec![center],
        })
        .filter_map(|p| s.points.get(p).copied())
        .collect();
    let over = |frame: &sketch::Frame| -> usize {
        let outlines = outlines_in_plane(frame, &stored.faces);
        ends.iter()
            .filter(|p| outlines.iter().any(|o| within_or_on(o, [p.x, p.y])))
            .count()
    };
    !ends.is_empty() && over(turned) == 0 && over(unturned) == ends.len()
}

/// The loops of the stored planar faces that lie in the plane of `frame`, in
/// its coordinates (metres).
fn outlines_in_plane(
    frame: &sketch::Frame,
    faces: &[super::faces::StoredFace],
) -> Vec<Vec<[f64; 2]>> {
    let (x, y, normal) = (frame.axis(0), frame.axis(1), frame.axis(2));
    let from = |p: [f64; 3]| -> [f64; 3] { std::array::from_fn(|i| p[i] - frame.origin[i]) };
    faces
        .iter()
        .filter(|f| {
            f.plane.is_some_and(|(p, n)| {
                dot3(n, normal).abs() > 1.0 - 1e-9 && dot3(from(p), normal).abs() < ON_FACE
            })
        })
        .flat_map(|f| &f.loops)
        .map(|l| {
            l.iter()
                .map(|&p| [dot3(from(p), x), dot3(from(p), y)])
                .collect()
        })
        .collect()
}

/// How near a sketch's plane and points lie to a stored face's to be on it
/// (metres): the import's 0.01 mm.
const ON_FACE: f64 = 1e-5;

/// Whether `p` lies inside the closed polygon `outline` or on its border
/// ([`ON_FACE`]).
fn within_or_on(outline: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut inside = false;
    for (i, &a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        let (d, w) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
        let length = d[0] * d[0] + d[1] * d[1];
        let t = if length > 0.0 {
            ((w[0] * d[0] + w[1] * d[1]) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if (w[0] - t * d[0]).hypot(w[1] - t * d[1]) <= ON_FACE {
            return true;
        }
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / d[1] * d[0] {
            inside = !inside;
        }
    }
    inside
}

/// How many of a sketch's profile curves lie on the stored bodies when it
/// is placed by `frame`: a line whose ends lie on a planar face's plane
/// square to the sketch (a wall it made), an arc or circle whose circle a
/// cylinder about an axis along the sketch's normal has (within the
/// import's 0.01 mm); a line or circle on an edge a stored fillet or
/// chamfer was made on too (a blend that took the wall away whole leaves
/// no wall to lie on), and a line on an edge a split line made between two
/// flat pieces (NIST's FTC 8, mitcad#6526). A sketch on a face whose axes are turned in its plane
/// (`sketch::Sketch::unturned`) lies where more of them do: the turn half
/// a turn about the normal that the face's own frame contradicts *(the
/// private corpus: split collars' and chainsaw bars' cuts whose regions
/// the stored bodies show material in under the turn)* (mitcad#2930).
fn fit_on_stored(s: &Sketch, frame: &sketch::Frame, stored: &StoredFaces) -> usize {
    const TOL: f64 = 1e-5;
    let normal = frame.axis(2);
    let at = |p: usize| -> Option<[f64; 3]> {
        let q = s.points.get(p)?;
        Some(std::array::from_fn(|r| {
            frame.rotation[r][0] * q.x + frame.rotation[r][1] * q.y + frame.origin[r]
        }))
    };
    let on_wall = |a: [f64; 3], b: [f64; 3]| {
        stored.planes.iter().any(|pl| {
            let off = |p: [f64; 3]| {
                let w: [f64; 3] = std::array::from_fn(|i| p[i] - pl.origin[i]);
                dot3(w, pl.normal).abs()
            };
            dot3(pl.normal, normal).abs() < 1e-6 && off(a) < TOL && off(b) < TOL
        })
    };
    let on_cylinder = |c: [f64; 3], r: f64| {
        stored.cylinders.iter().any(|cy| {
            let w: [f64; 3] = std::array::from_fn(|i| c[i] - cy.origin[i]);
            let h = dot3(w, cy.axis);
            let off: [f64; 3] = std::array::from_fn(|i| w[i] - h * cy.axis[i]);
            dot3(cy.axis, normal).abs() > 1.0 - 1e-9
                && (cy.radius - r).abs() < TOL
                && dot3(off, off).sqrt() < TOL
        })
    };
    // The edges stored fillets and chamfers were made on: where a wall the
    // sketch made met another face, also where the blend took the wall
    // away whole *(the private corpus: chainsaw bars whose pockets a
    // chamfer as deep as the pocket left no wall)*.
    // Either reading of one that took its wall away whole (its foot lies
    // on the lower face): seen along the sketch's normal.
    let readings: Vec<([f64; 3], [f64; 3], Option<super::edges::Arc>)> = stored
        .fillets
        .iter()
        .chain(&stored.chamfers)
        .flat_map(|e| {
            std::iter::once((e.start, e.end, e.arc)).chain(e.foot.map(|f| (f.start, f.end, f.arc)))
        })
        .collect();
    let on_blend_line = |a: [f64; 3], b: [f64; 3]| {
        let line = super::edges::SketchLine {
            start: a,
            end: b,
            normal,
        };
        readings
            .iter()
            .any(|(s, e, arc)| arc.is_none() && line_over(&line, *s, *e))
    };
    let on_blend_circle = |c: [f64; 3], r: f64| {
        let circle = SketchArc {
            centre: c,
            axis: normal,
            radius: r,
        };
        readings
            .iter()
            .filter_map(|(_, _, arc)| arc.as_ref())
            .any(|arc| circle_over(&circle, arc))
    };
    // The edges a split line made: its sketch makes no wall.
    let splits = super::on_faces::split_steps(&stored.faces);
    let on_split = |a: [f64; 3], b: [f64; 3]| {
        splits
            .iter()
            .any(|&step| super::on_faces::step_over(a, b, normal, step))
    };
    s.curves
        .iter()
        .enumerate()
        .filter(|(k, _)| s.construction.get(*k) != Some(&true))
        .filter(|(_, c)| match **c {
            Curve::Line { start, end } => match (at(start), at(end)) {
                (Some(a), Some(b)) => on_wall(a, b) || on_blend_line(a, b) || on_split(a, b),
                _ => false,
            },
            Curve::Arc { start, center, .. }
            | Curve::Circle {
                center,
                seam: start,
            } => match (at(center), s.points.get(center), s.points.get(start)) {
                (Some(c), Some(pc), Some(ps)) => {
                    let r = (ps.x - pc.x).hypot(ps.y - pc.y);
                    on_cylinder(c, r) || on_blend_circle(c, r)
                }
                _ => false,
            },
            Curve::Spline { .. } => false,
        })
        .count()
}

/// The stored bodies' faces the holes are found by.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoredFaces {
    pub cylinders: Vec<Cylinder>,
    pub planes: Vec<Plane>,
    /// The edges fillets and chamfers were made on ([`super::edges`]).
    pub fillets: Vec<super::edges::BlendEdge>,
    pub chamfers: Vec<super::edges::BlendEdge>,
    /// Every face with its id, for the features that name faces
    /// ([`super::faces`]).
    pub faces: Vec<super::faces::StoredFace>,
    /// Each named face's feature id and its surface's kind in words
    /// (`flat`, `cylindrical between flat and flat …`), for a blend whose
    /// edges are not found ([`super::edges::face_descriptions`]).
    pub face_kinds: Vec<(u32, String)>,
    /// Per feature id, its faces that give no fillet's or chamfer's edge, by
    /// kind ([`super::edges::blend_edges_and_rest`]).
    pub edgeless: Vec<(u32, &'static str)>,
    /// The imported bodies' faces a mirror of bodies may have been about,
    /// best first ([`super::mirror::mirror_faces`]).
    pub mirror_faces: Vec<super::mirror::MirrorFace>,
    /// Fillets whose side face a later fillet took away whole, whose edges
    /// the sketches' lines give ([`super::edges::Lost`]).
    pub lost: Vec<super::edges::Lost>,
    /// Fillets that may have rolled over a wall narrower than their radius,
    /// whose edges the sketches' lines give ([`super::edges::Swallowed`]).
    pub swallowed: Vec<super::edges::Swallowed>,
    /// Fillets that rolled over such a wall onto an extruded curve, whose
    /// faces give no edge: the sketches' lines give it
    /// ([`super::edges::RolledOver`]).
    pub rolled_over: Vec<super::edges::RolledOver>,
    /// Whether a stored body is placed by a transform: its faces are left
    /// out of the lists above (mitcad#2930).
    pub moved_bodies: bool,
    /// Per face of `faces`, in its order: its surface's kind and a point
    /// inside it ([`super::faces::surface_points`]; empty where not read).
    pub surface_points: Vec<(&'static str, Option<[f64; 3]>)>,
    /// Every stored body, for the moves and copies of bodies
    /// ([`super::moves`]).
    pub bodies: Vec<StoredBody>,
    /// The imported bodies' faces, where the history starts from them:
    /// the faces an extrusion goes up to that a later feature covered
    /// (mitcad#2930).
    pub imported_faces: Vec<super::faces::StoredFace>,
    /// Per face of `imported_faces`: its surface's kind and a point inside
    /// it, as `surface_points`.
    pub imported_points: Vec<(&'static str, Option<[f64; 3]>)>,
    /// Per face of `imported_faces`: its body in `imported_bodies` and its
    /// place there, for a B-spline face's point ([`super::faces::spline_point`]).
    pub imported_at: Vec<(usize, usize)>,
    pub imported_bodies: Vec<mitcad_asm::brep::Body>,
    /// The same for `faces`: per face its body in `final_bodies` and its
    /// place there.
    pub final_at: Vec<(usize, usize)>,
    pub final_bodies: Vec<mitcad_asm::brep::Body>,
    /// The centre of volume of the part's one stored body, where the caller
    /// has measured it: what a scale of it is about (mitcad#6547).
    pub centre: Option<[f64; 3]>,
}

impl StoredFaces {
    /// The surface (as the dump names it) and a point inside one of `faces`
    /// or `imported_faces` (mitcad#6526: a curved face too, where before
    /// only flat ones were named). None where no such point was found.
    pub fn face_point(&self, face: &super::faces::StoredFace) -> Option<(&'static str, [f64; 3])> {
        if face.plane.is_some() {
            return Some(("Plane", super::faces::inner_point(face)?));
        }
        let of = |list: &[super::faces::StoredFace],
                  points: &[(&'static str, Option<[f64; 3]>)],
                  at: &[(usize, usize)],
                  bodies: &[mitcad_asm::brep::Body]| {
            let k = list.iter().position(|f| std::ptr::eq(f, face))?;
            let (kind, point) = *points.get(k)?;
            let point = point.or_else(|| {
                let &(body, place) = at.get(k)?;
                super::faces::spline_point(bodies.get(body)?, place)
            })?;
            Some((kind, point))
        };
        let (kind, point) = of(
            &self.faces,
            &self.surface_points,
            &self.final_at,
            &self.final_bodies,
        )
        .or_else(|| {
            of(
                &self.imported_faces,
                &self.imported_points,
                &self.imported_at,
                &self.imported_bodies,
            )
        })?;
        let surface = match kind {
            "cylinder" => "Cylinder",
            "cone" => "Cone",
            "sphere" => "Sphere",
            "torus" => "Torus",
            "bspline" => "BSplineSurface",
            _ => return None,
        };
        Some((surface, point))
    }

    /// The same as the dump's reference to a face.
    pub fn face_reference(&self, face: &super::faces::StoredFace) -> Option<Value> {
        let (surface, point) = self.face_point(face)?;
        Some(super::dressup::face_ref(point, surface))
    }
}

/// A stored body as the moves of bodies see it (metres): its faces' ids,
/// the middle points of its edges where the body lies, and the placement
/// the file keeps for it (a body a move placed), its rotation's rows and
/// its translation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoredBody {
    pub ids: Vec<Vec<i64>>,
    pub points: Vec<[f64; 3]>,
    pub placed: Option<([[f64; 3]; 3], [f64; 3])>,
}

/// An arc or circle of a sketch read (metres, model coordinates).
#[derive(Debug, Clone, Copy, PartialEq)]
struct SketchArc {
    centre: [f64; 3],
    axis: [f64; 3],
    radius: f64,
}

/// The arcs and circles of a sketch in model coordinates; not those
/// converted from model edges or other sketches' curves, which lie on the
/// edges the sketch's own cut did not make (mitcad#5533).
fn sketch_arcs(s: &Sketch, frame: &sketch::Frame) -> Vec<SketchArc> {
    s.curves
        .iter()
        .enumerate()
        .filter(|(k, _)| s.converted.get(*k) != Some(&true))
        .filter_map(|(_, c)| {
            let (centre, on) = match *c {
                Curve::Arc { start, center, .. } => (center, start),
                Curve::Circle { center, seam } => (center, seam),
                Curve::Line { .. } | Curve::Spline { .. } => return None,
            };
            let (c, p) = (s.points[centre], s.points[on]);
            let model: [f64; 3] = std::array::from_fn(|r| {
                frame.rotation[r][0] * c.x + frame.rotation[r][1] * c.y + frame.origin[r]
            });
            Some(SketchArc {
                centre: model,
                axis: frame.axis(2),
                radius: (p.x - c.x).hypot(p.y - c.y),
            })
        })
        .collect()
}

/// The lines of a sketch in model coordinates, with its normal; not those
/// converted from model edges or other sketches' curves (mitcad#5533).
fn sketch_lines(s: &Sketch, frame: &sketch::Frame) -> Vec<super::edges::SketchLine> {
    let at = |p: usize| -> Option<[f64; 3]> {
        let q = s.points.get(p)?;
        Some(std::array::from_fn(|r| {
            frame.rotation[r][0] * q.x + frame.rotation[r][1] * q.y + frame.origin[r]
        }))
    };
    s.curves
        .iter()
        .enumerate()
        .filter(|(k, _)| s.converted.get(*k) != Some(&true))
        .filter_map(|(_, c)| match *c {
            Curve::Line { start, end } => Some(super::edges::SketchLine {
                start: at(start)?,
                end: at(end)?,
                normal: frame.axis(2),
            }),
            _ => None,
        })
        .collect()
}

/// An edge as the dump's fingerprint (cm): found by its middle and length;
/// a circular one also by its circle (a whole circle by its length on it,
/// wherever the replay's seam is).
fn edge_fingerprint(e: &super::edges::BlendEdge) -> Value {
    let cm = |v: [f64; 3]| v.map(|x| x * CM);
    // A curved edge (a rolling-ball blend's between curved faces): its
    // ends, its middle along it and its length.
    if let Some(along) = e.along {
        // A closed one also its curve: the replay's may start elsewhere, so
        // that its middle is another point of it.
        let own = along
            .round
            .as_ref()
            .and_then(super::edges::round_curve)
            .map_or_else(
                || json!({}),
                |(poles, _)| {
                    let pieces = super::edges::ROUND;
                    let knots: Vec<f64> = (0..=pieces)
                        .flat_map(|k| {
                            let times = if k == 0 || k == pieces { 4 } else { 3 };
                            std::iter::repeat_n(k as f64, times)
                        })
                        .collect();
                    json!({"closed_curve": {"type": "NurbsCurve3D", "nurbs": {
                        "degree": 3, "knots": knots, "range": [0.0, pieces as f64],
                        "controlPoints": poles.into_iter().map(cm).collect::<Vec<_>>()}}})
                },
            );
        return json!({"kind": "edge", "objectType": "BRepEdge",
            "geometry": {"type": "NurbsCurve3D"},
            "start_point": cm(e.start), "end_point": cm(e.end), "mid_point": cm(along.mid),
            "length": along.length * CM, "_f3d": own});
    }
    if let Some(a) = e.arc {
        let closed = (0..3).all(|i| (e.start[i] - e.end[i]).abs() < 1e-12);
        let geometry = if closed {
            json!({"type": "Circle3D", "center": cm(a.centre), "normal": a.normal,
                   "radius": a.radius * CM})
        } else {
            json!({"type": "Arc3D", "center": cm(a.centre), "normal": a.normal,
                   "radius": a.radius * CM, "startPoint": cm(e.start), "endPoint": cm(e.end)})
        };
        return json!({"kind": "edge", "objectType": "BRepEdge", "geometry": geometry,
            "start_point": cm(e.start), "end_point": cm(e.end), "mid_point": cm(a.mid),
            "length": a.length * CM, "_f3d": {"direction": a.direction}});
    }
    let mid: [f64; 3] = std::array::from_fn(|i| (e.start[i] + e.end[i]) / 2.0);
    let d: [f64; 3] = std::array::from_fn(|i| e.end[i] - e.start[i]);
    let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    // `_f3d` without a direction (which face lies on the edge's left is not
    // known here; a two-distance chamfer's edge gets one where it is,
    // [`first_distance_on_left`]): the replay looks for it as for the stream decoder's
    // edges, also split where the replay splits it, a little off, and
    // traced when missing (mitcad#2930).
    json!({"kind": "edge", "objectType": "BRepEdge",
        "geometry": {"type": "Line3D", "startPoint": cm(e.start), "endPoint": cm(e.end)},
        "start_point": cm(e.start), "end_point": cm(e.end), "mid_point": cm(mid),
        "length": length * CM, "_f3d": {}})
}

/// A two-distance chamfer's edge as the replay reads its sides: running
/// with the face of the file's first distance on its left (seen from
/// outside that face), with its direction (`_f3d.direction`, a straight
/// edge's too). The stored chamfer face's distance on each face tells
/// which face that is ([`super::edges::BlendEdge::size_on_left`]): the
/// edge is turned where its `size` is the second distance. Other blends,
/// and edges whose sides are not known or whose two distances do not tell
/// (the replay then takes its own reading), as they are (mitcad#2930: a
/// pocket's floor chamfered 1.59 mm up its 1.6 mm wall and 4.5 mm along
/// its floor came in the other way round).
fn first_distance_on_left(blend: Blend, e: &super::edges::BlendEdge) -> Value {
    let Blend::Two(d1, _) = blend else {
        return edge_fingerprint(e);
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let turn = match (near(e.size, d1), near(e.size2, d1)) {
        _ if !e.size_on_left => return edge_fingerprint(e),
        (true, false) => false,
        (false, true) => true,
        _ => return edge_fingerprint(e),
    };
    let mut edge = *e;
    if turn {
        std::mem::swap(&mut edge.start, &mut edge.end);
        std::mem::swap(&mut edge.size, &mut edge.size2);
        if let Some(a) = edge.arc.as_mut() {
            a.direction = a.direction.map(|x| -x);
        }
    }
    let mut v = edge_fingerprint(&edge);
    if edge.arc.is_none() {
        let d: [f64; 3] = std::array::from_fn(|i| edge.end[i] - edge.start[i]);
        let length = dot3(d, d).sqrt();
        if length > 1e-12 {
            v["_f3d"]["direction"] = json!(d.map(|x| x / length));
        }
    }
    v
}

/// Whether a sketch line lies over the straight edge `a`..`b` seen along
/// the sketch's normal (within the import's 0.01 mm; metres).
fn line_over(l: &super::edges::SketchLine, a: [f64; 3], b: [f64; 3]) -> bool {
    const TOL: f64 = 1e-5;
    let flat = |v: [f64; 3]| -> [f64; 3] {
        let k = dot3(v, l.normal);
        std::array::from_fn(|i| v[i] - k * l.normal[i])
    };
    let d = flat(std::array::from_fn(|i| l.end[i] - l.start[i]));
    let len = dot3(d, d).sqrt();
    if len < TOL {
        return false;
    }
    let off = |p: [f64; 3]| {
        let w = flat(std::array::from_fn(|i| p[i] - l.start[i]));
        let along = dot3(w, d) / len;
        (dot3(w, w) - along * along).max(0.0).sqrt()
    };
    off(a) < TOL && off(b) < TOL
}

/// Whether a sketch's arc or circle lies over the circle `a` seen along
/// the sketch's normal (metres).
fn circle_over(s: &SketchArc, a: &super::edges::Arc) -> bool {
    const TOL: f64 = 1e-5;
    let w: [f64; 3] = std::array::from_fn(|i| a.centre[i] - s.centre[i]);
    let along = dot3(w, s.axis);
    let off: [f64; 3] = std::array::from_fn(|i| w[i] - along * s.axis[i]);
    dot3(s.axis, a.normal).abs() > 1.0 - 1e-9
        && (s.radius - a.radius).abs() < TOL
        && dot3(off, off).sqrt() < TOL
}

/// A chamfer that took the wall it was made on away whole
/// ([`super::edges::BlendEdge::foot`]) as a sketch read before shows it:
/// the wall's foot where a line or an arc of a sketch lies over it (the
/// wall the sketch's cut made) and none over the mouth, else the mouth
/// (mitcad#2930: a pocket's floor edges chamfered as deep as the pocket,
/// filling its foot, came in as its mouth, which the replay's pocket does
/// not have there).
fn by_sketch_wall(
    e: &super::edges::BlendEdge,
    lines: &[super::edges::SketchLine],
    arcs: &[SketchArc],
) -> super::edges::BlendEdge {
    let Some(foot) = e.foot else {
        return *e;
    };
    let shows = |start: [f64; 3], end: [f64; 3], arc: Option<super::edges::Arc>| match arc {
        None => lines.iter().any(|l| line_over(l, start, end)),
        Some(a) => arcs.iter().any(|s| circle_over(s, &a)),
    };
    if shows(foot.start, foot.end, foot.arc) && !shows(e.start, e.end, e.arc) {
        super::edges::BlendEdge {
            start: foot.start,
            end: foot.end,
            arc: foot.arc,
            size: foot.size,
            size2: foot.size2,
            size_on_left: true,
            foot: None,
            ..*e
        }
    } else {
        *e
    }
}

/// A blend's cross section, as its dimensions give it (metres, radians).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Blend {
    /// A fillet's radius.
    Fillet(f64),
    /// A chamfer of one distance on both faces.
    Equal(f64),
    /// A chamfer of two distances.
    Two(f64, f64),
    /// A chamfer of a distance and an angle.
    Angle(f64, f64),
}

impl Blend {
    /// Whether a stored blend's two distances are this one's.
    fn fits(self, e: &super::edges::BlendEdge) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let pair = |a: f64, b: f64| {
            (near(e.size, a) && near(e.size2, b)) || (near(e.size, b) && near(e.size2, a))
        };
        match self {
            Blend::Fillet(r) | Blend::Equal(r) => pair(r, r),
            Blend::Two(a, b) => pair(a, b),
            // The angle from either face (the file's convention is not
            // settled; the stored distances decide).
            Blend::Angle(d, angle) => pair(d, d * angle.tan()) || pair(d, d / angle.tan()),
        }
    }

    /// Its first size, which tells blends of one kind apart without the
    /// stored faces' names.
    fn size(self) -> f64 {
        match self {
            Blend::Fillet(v) | Blend::Equal(v) | Blend::Two(v, _) | Blend::Angle(v, _) => v,
        }
    }
}

/// The edges of a fillet or chamfer that changed nothing in the stored
/// bodies (it failed in the file), by the faces its records in
/// `from..to` name each one between ([`super::faces::edge_face_pairs`],
/// `own` its feature id): the edges between those faces on a stored body
/// (`size` the blend's, metres), as the replay finds them (mitcad#2929).
/// None where a pair has no edge there (a later feature changed it).
fn failed_blend_edges(
    stream: &[u8],
    from: usize,
    to: usize,
    own: u32,
    size: f64,
    stored: &StoredFaces,
) -> Option<Vec<Value>> {
    let pairs = super::faces::edge_face_pairs(stream, from, to, own);
    if pairs.is_empty() {
        if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
            eprintln!("sldprt: its records name no edges by pairs of faces");
        }
        return None;
    }
    let named = |key: &super::faces::FaceKey| -> Vec<(usize, usize)> {
        stored
            .faces
            .iter()
            .zip(&stored.final_at)
            .filter(|(f, _)| f.ids.iter().any(|id| key.names(id)))
            .map(|(_, at)| *at)
            .collect()
    };
    let trace = std::env::var_os("MITCAD_IMPORT_TRACE").is_some();
    let mut edges = Vec::new();
    for (a, b) in &pairs {
        let mut found = Vec::new();
        for (body, fa) in named(a) {
            for (other, fb) in named(b) {
                if other == body {
                    let between = stored
                        .final_bodies
                        .get(body)
                        .and_then(|body| super::edges::edges_between(body, fa, fb, size));
                    if trace && between.is_none() {
                        eprintln!("sldprt: an edge between faces {fa} and {fb} is not read");
                    }
                    found.extend(between?);
                }
            }
        }
        if trace {
            eprintln!(
                "sldprt: edge between {a:?} and {b:?}: stored faces named {} and {}, {} edges",
                named(a).len(),
                named(b).len(),
                found.len()
            );
        }
        if found.is_empty() {
            return None;
        }
        edges.extend(found.iter().map(edge_fingerprint));
    }
    Some(edges)
}

/// A fillet's or chamfer's edges. Where the stored bodies name their faces,
/// those of the faces its own feature id names whose sizes are its; else
/// those of the stored bodies' blends of its size, an error when another
/// blend of the kind has the same size (their edges are not told apart) or
/// it is a chamfer of two sizes; an error too when none is found.
fn blend_edges_of(
    blend: Blend,
    sizes: &[f64],
    feature: Option<u32>,
    found: &[super::edges::BlendEdge],
    arcs: &[SketchArc],
    lines: &[super::edges::SketchLine],
    kinds: &[(u32, String)],
) -> Result<Vec<Value>, String> {
    let size = blend.size();
    // The stored bodies name each blend face's feature: its own faces'
    // edges, whatever other blends of its size there are; a chamfer that
    // took a step's ring away whole by its sizes ([`step_edges`]).
    if let Some(f) = feature
        && found.iter().any(|e| e.named())
    {
        let mut edges: Vec<Value> = found
            .iter()
            .filter(|e| e.named_by(f) && e.step.is_none() && blend.fits(e))
            .map(|e| first_distance_on_left(blend, &by_sketch_wall(e, lines, arcs)))
            .collect();
        if edges.is_empty() {
            edges = step_edges(blend, f, found);
        }
        if edges.is_empty() {
            // Its faces there, by kind, to say what the edges were not
            // found among.
            let mut counts: Vec<(&str, usize)> = Vec::new();
            for (_, k) in kinds.iter().filter(|(g, _)| *g == f) {
                match counts.iter_mut().find(|(c, _)| *c == k.as_str()) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((k.as_str(), 1)),
                }
            }
            if counts.is_empty() {
                return Err("its edges were not found on the stored bodies".into());
            }
            let list: Vec<String> = counts.iter().map(|(k, n)| format!("{n} {k}")).collect();
            return Err(format!(
                "its edges were not found on the stored bodies (its faces there: {})",
                list.join(", ")
            ));
        }
        return Ok(edges);
    }
    // (A 45° angle is one size: its distance on both faces square to each
    // other, as the stored blends of its size show it.)
    let one_size = |a: f64| (a - std::f64::consts::FRAC_PI_4).abs() <= 1e-9;
    if matches!(blend, Blend::Two(..)) || matches!(blend, Blend::Angle(_, a) if !one_size(a)) {
        return Err(
            "a chamfer of two sizes is translated only where the stored bodies name their faces"
                .into(),
        );
    }
    if sizes.iter().filter(|s| (*s - size).abs() < 1e-9).count() > 1 {
        return Err("another of its kind has the same size: their edges are not told apart".into());
    }
    // A rounded corner an extruded sketch arc made looks like a fillet.
    let from_sketch = |e: &super::edges::BlendEdge| {
        e.axis.is_some_and(|(p, a)| {
            arcs.iter().any(|arc| {
                let w: [f64; 3] = std::array::from_fn(|i| arc.centre[i] - p[i]);
                let along = dot3(w, a);
                let off: [f64; 3] = std::array::from_fn(|i| w[i] - along * a[i]);
                (arc.radius - e.size).abs() < 1e-6
                    && dot3(arc.axis, a).abs() > 1.0 - 1e-6
                    && dot3(off, off).sqrt() < 1e-6
            })
        })
    };
    let edges: Vec<Value> = found
        .iter()
        .filter(|e| e.step.is_none() && blend.fits(e) && !from_sketch(e))
        .map(edge_fingerprint)
        .collect();
    if edges.is_empty() {
        return Err("its edges were not found on the stored bodies".into());
    }
    Ok(edges)
}

/// The faces that give no edge (`edgeless`, as [`StoredFaces::edgeless`])
/// less those whose edges the sketches' lines gave (`rolled`, each of one
/// cylindrical face; mitcad#7117).
fn still_edgeless(
    edgeless: &[(u32, &'static str)],
    rolled: &[super::edges::BlendEdge],
) -> Vec<(u32, &'static str)> {
    let mut left = edgeless.to_vec();
    for edge in rolled {
        if let Some(k) = left
            .iter()
            .position(|&(f, kind)| kind == "cylindrical" && edge.named_by(f))
        {
            left.remove(k);
        }
    }
    left
}

/// What a fillet or chamfer says of its own faces on the stored bodies that
/// give no edge (mitcad#6526): it rounded something there that its edges do
/// not have.
fn faces_without_edges_note(feature: u32, edgeless: &[(u32, &'static str)]) -> Option<String> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for (_, kind) in edgeless.iter().filter(|(f, _)| *f == feature) {
        match counts.iter_mut().find(|(k, _)| k == kind) {
            Some((_, n)) => *n += 1,
            None => counts.push((kind, 1)),
        }
    }
    let all: usize = counts.iter().map(|(_, n)| n).sum();
    let list: Vec<String> = counts.iter().map(|(k, n)| format!("{n} {k}")).collect();
    match all {
        0 => None,
        1 => Some(format!(
            "one of its faces gives no edge ({}): the edge it worked on there may be missing",
            list.join(", ")
        )),
        _ => Some(format!(
            "{all} of its faces give no edge ({}): the edges it worked on there may be missing",
            list.join(", ")
        )),
    }
}

/// The edge sets of a fillet whose radius runs along its edges
/// ([`super::edges::variable`]), one per edge: `radii` its dimensions (m) in
/// their order, `feature` its own id, `order` the features in the history's
/// order.
fn variable_sets(
    radii: &[f64],
    feature: u32,
    order: &[u32],
    stored: &StoredFaces,
) -> Result<Vec<Value>, String> {
    use super::edges::variable::{self, Law};
    if radii.is_empty() || !radii.len().is_multiple_of(2) || radii.iter().any(|r| *r <= 0.0) {
        return Err("its radii were not read".into());
    }
    let mut edges = Vec::new();
    for (b, body) in stored.final_bodies.iter().enumerate() {
        let ids: Vec<Vec<Vec<i64>>> = stored
            .faces
            .iter()
            .zip(&stored.final_at)
            .filter(|(_, at)| at.0 == b)
            .map(|(f, _)| f.ids.clone())
            .collect();
        edges.extend(variable::variable_edges(body, &ids, order, feature));
    }
    let length = |v: f64| json!({"kind": "parameter", "value": v * CM, "unit": "cm"});
    let mut sets = Vec::new();
    for (k, pair) in radii.as_chunks::<2>().0.iter().enumerate() {
        let mine: Vec<&variable::VariableEdge> = edges
            .iter()
            .filter(|e| usize::try_from(e.place) == Ok(k + 1))
            .collect();
        // (Its face in pieces: each gives the one edge.)
        let Some(edge) = mine.first() else {
            return Err("one of its edges was not found on the stored bodies".into());
        };
        let apart = |p: [f64; 3], q: [f64; 3]| (0..3).any(|i| (p[i] - q[i]).abs() > 1e-5);
        if mine.iter().any(|e| {
            (apart(e.start, edge.start) || apart(e.end, edge.end))
                && (apart(e.start, edge.end) || apart(e.end, edge.start))
        }) {
            return Err("the stored faces give one of its edges two lengths".into());
        }
        let (turned, law) = edge.run([pair[0], pair[1]]).ok_or(
            "the radius along its stored faces does not run between its radii: not translated yet",
        )?;
        let (start, end) = if turned {
            (edge.end, edge.start)
        } else {
            (edge.start, edge.end)
        };
        let line = super::edges::BlendEdge {
            size: pair[0],
            size2: pair[0],
            start,
            end,
            axis: None,
            arc: None,
            features: [None; 4],
            step: None,
            size_on_left: false,
            foot: None,
            along: None,
        };
        let mut set = json!({"_type": "VariableRadiusFilletEdgeSet",
            "continuity": "TangentSurfaceContinuityType", "isTangentChain": false,
            "startRadius": length(pair[0]), "endRadius": length(pair[1]),
            "edges": [edge_fingerprint(&line)]});
        if law == Law::Smooth {
            set["radiusLaw"] = json!("level");
        }
        sets.push(set);
    }
    Ok(sets)
}

/// The edges of a chamfer that took a step's ring away whole, its faces
/// named by `feature` ([`super::edges::Step`]): its distance on the
/// remaining cylinder from its sizes, where its slope agrees (a distance
/// and an angle to either face, equal distances at 45°, two distances in
/// the slope's ratio), and at least as far as it runs on the stored body;
/// each edge its stored circle moved that far towards the ring.
fn step_edges(blend: Blend, feature: u32, found: &[super::edges::BlendEdge]) -> Vec<Value> {
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0);
    found
        .iter()
        .filter(|e| e.named_by(feature))
        .filter_map(|e| {
            let step = e.step?;
            let angle = step.slope.atan();
            // The chamfer's distance on the remaining cylinder (metres).
            let along = match blend {
                Blend::Angle(d, a) if (angle - a).abs() < 1e-5 => d,
                Blend::Angle(d, a) if (angle - (std::f64::consts::FRAC_PI_2 - a)).abs() < 1e-5 => {
                    d * a.tan()
                }
                Blend::Equal(d) if (angle - std::f64::consts::FRAC_PI_4).abs() < 1e-5 => d,
                Blend::Two(a, b) if close(a / b, step.slope) => b,
                Blend::Two(a, b) if close(b / a, step.slope) => a,
                _ => return None,
            };
            // It ran past the ring: as far along the cylinder as the stored
            // chamfer at least.
            if along + 1e-9 < e.size2 {
                return None;
            }
            let moved = |p: [f64; 3]| -> [f64; 3] {
                std::array::from_fn(|i| p[i] + along * step.toward[i])
            };
            let arc = e.arc.map(|a| super::edges::Arc {
                centre: moved(a.centre),
                mid: moved(a.mid),
                ..a
            });
            let edge = super::edges::BlendEdge {
                start: moved(e.start),
                end: moved(e.end),
                arc,
                step: None,
                ..*e
            };
            Some(edge_fingerprint(&edge))
        })
        .collect()
}

/// Of a distance-and-angle chamfer on circular edges (whose edges run with
/// the plane's face on their left, [`super::edges`]), whether its distance
/// lies on the other face: its stored edges' second distance is the
/// chamfer's (their first is on the plane). None where its edges are not
/// circular or do not tell: the replay then tries either face.
fn distance_on_second(
    blend: Blend,
    feature: Option<u32>,
    found: &[super::edges::BlendEdge],
) -> Option<bool> {
    let Blend::Angle(d, angle) = blend else {
        return None;
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    // A chamfer that took the face beside its edge away whole (a ring
    // narrower than its run, `Step`): its cone's slope, run over rise
    // along the cylinder, is the angle's tangent where the distance lies
    // on the cylinder (the second face), its cotangent where on the plane
    // (mitcad#2930: a threaded ring's 2 mm, 70 degree chamfer across its
    // 5 mm top). Its sizes are the ring's, not the chamfer's.
    let slope_fits = |e: &super::edges::BlendEdge, on_cylinder: bool| {
        e.step.is_some_and(|st| {
            let a = if on_cylinder {
                st.slope.atan()
            } else {
                (1.0 / st.slope).atan()
            };
            (a - angle).abs() < 0.01
        })
    };
    let mine: Vec<&super::edges::BlendEdge> = found
        .iter()
        .filter(|e| {
            (blend.fits(e) || slope_fits(e, true) || slope_fits(e, false))
                && feature.is_none_or(|f| !e.named() || e.named_by(f))
        })
        .collect();
    if mine.is_empty() || mine.iter().any(|e| e.arc.is_none()) {
        return None;
    }
    let by_slope = |e: &&&super::edges::BlendEdge, on_cylinder: bool| slope_fits(e, on_cylinder);
    let first = mine
        .iter()
        .filter(|e| (e.step.is_none() && near(e.size, d)) || by_slope(e, false))
        .count();
    let second = mine
        .iter()
        .filter(|e| (e.step.is_none() && near(e.size2, d) && !near(e.size, d)) || by_slope(e, true))
        .count();
    match (first, second) {
        (f, 0) if f > 0 => Some(false),
        (0, s) if s > 0 => Some(true),
        _ => None,
    }
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// How many of an extrusion's wall points (`faces::wall_points`, metres,
/// 0.1 mm off its walls) lie beside a sketch's curves that are not
/// construction geometry, seen along its normal: within half a millimetre
/// of one (a spline: of its control polygon), as its walls are those
/// curves drawn out *(the private corpus: bars whose tip cut and end cut
/// follow their two sketches, the tip cut taking the first)*.
fn walls_over(s: &Sketch, frame: &sketch::Frame, walls: &[[f64; 3]]) -> usize {
    let n = s.points.len();
    let segment = |p: [f64; 2], a: sketch::Point, b: sketch::Point| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((p[0] - a.x) * dx + (p[1] - a.y) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p[0] - a.x - t * dx).hypot(p[1] - a.y - t * dy)
    };
    let near = |p: [f64; 2]| -> f64 {
        let mut best = f64::INFINITY;
        for (k, c) in s.curves.iter().enumerate() {
            if s.construction.get(k) == Some(&true) {
                continue;
            }
            let d = match *c {
                Curve::Line { start, end } if start < n && end < n => {
                    segment(p, s.points[start], s.points[end])
                }
                Curve::Spline { index, .. } => s.splines.get(index).map_or(f64::INFINITY, |sp| {
                    sp.poles
                        .windows(2)
                        .map(|w| segment(p, w[0], w[1]))
                        .fold(f64::INFINITY, f64::min)
                }),
                Curve::Arc { start, center, .. }
                | Curve::Circle {
                    center,
                    seam: start,
                } if start < n && center < n => {
                    let (a, c) = (s.points[start], s.points[center]);
                    let r = (a.x - c.x).hypot(a.y - c.y);
                    ((p[0] - c.x).hypot(p[1] - c.y) - r).abs()
                }
                _ => f64::INFINITY,
            };
            best = best.min(d);
        }
        best
    };
    let (x, y) = (frame.axis(0), frame.axis(1));
    walls
        .iter()
        .filter(|w| {
            let d = [
                w[0] - frame.origin[0],
                w[1] - frame.origin[1],
                w[2] - frame.origin[2],
            ];
            near([dot3(d, x), dot3(d, y)]) <= 5e-4
        })
        .count()
}

/// The normal a cut (feature id `cut`) runs against, by the stored planar
/// faces that lie in its sketch's plane around the sketch (its points' middle
/// inside one of the face's loops), metres; when there are some and they
/// agree. Such a face's outward normal: only the other side holds material.
/// But a face the cut itself named is where it started, on the material it
/// left: it ran the other way, out of that face *(NIST's CTC 2: pads before a
/// base's face, cut from the face's plane 40 mm outwards, the base whole;
/// mitcad#6526)*.
fn runs_against(
    s: &Sketch,
    frame: &sketch::Frame,
    faces: &[super::faces::StoredFace],
    cut: u32,
) -> Option<[f64; 3]> {
    let n = frame.axis(2);
    if s.points.is_empty() {
        return None;
    }
    let k = s.points.len() as f64;
    let middle = (
        s.points.iter().map(|p| p.x).sum::<f64>() / k,
        s.points.iter().map(|p| p.y).sum::<f64>() / k,
    );
    // A model point in the sketch's coordinates.
    let (u, v) = (frame.axis(0), frame.axis(1));
    let flat = |q: [f64; 3]| {
        let w: [f64; 3] = std::array::from_fn(|i| q[i] - frame.origin[i]);
        (dot3(w, u), dot3(w, v))
    };
    let inside = |poly: &[[f64; 3]]| {
        let pts: Vec<(f64, f64)> = poly.iter().map(|q| flat(*q)).collect();
        let mut odd = false;
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            if (a.1 > middle.1) != (b.1 > middle.1)
                && middle.0 < a.0 + (middle.1 - a.1) * (b.0 - a.0) / (b.1 - a.1)
            {
                odd = !odd;
            }
        }
        odd
    };
    // The faces' common normal: of those the cut named, and of the others.
    let (mut own, mut others): (Vec<[f64; 3]>, Vec<[f64; 3]>) = (Vec::new(), Vec::new());
    for f in faces {
        let Some((p, normal)) = f.plane else {
            continue;
        };
        let w: [f64; 3] = std::array::from_fn(|i| p[i] - frame.origin[i]);
        if dot3(normal, n).abs() < 1.0 - 1e-6 || dot3(w, n).abs() > 1e-5 {
            continue;
        }
        if !f.loops.iter().any(|l| l.len() >= 3 && inside(l)) {
            continue;
        }
        if f.ids.iter().any(|id| id.get(1) == Some(&i64::from(cut))) {
            own.push(normal.map(|v| -v));
        } else {
            others.push(normal);
        }
    }
    let found = if own.is_empty() { others } else { own };
    let &first = found.first()?;
    found
        .iter()
        .all(|&other| dot3(first, other) > 0.0)
        .then_some(first)
}

/// Whether every point lies on a stored planar face's plane whose normal
/// is along `normal` (either way).
fn on_stored_plane(points: &[[f64; 3]], normal: [f64; 3], planes: &[Plane]) -> bool {
    planes.iter().any(|p| {
        dot3(p.normal, normal).abs() > 1.0 - 1e-6
            && points.iter().all(|q| {
                let w: [f64; 3] = std::array::from_fn(|r| q[r] - p.origin[r]);
                dot3(w, p.normal).abs() < 1e-5
            })
    })
}

/// The ids of the nodes from `end` on that no node before it has: the
/// features after an item whose data ends there.
fn ids_after(nodes: &[Node], end: usize) -> BTreeSet<i64> {
    let end = end.min(nodes.len());
    let before: BTreeSet<u32> = nodes[..end].iter().map(|n| n.id).collect();
    nodes[end..]
        .iter()
        .map(|n| n.id)
        .filter(|id| !before.contains(id))
        .map(i64::from)
        .collect()
}

/// Whether the stored planar faces on the plane of `points` and `normal`
/// (as [`on_stored_plane`]) were all made by features after the item
/// (`later`, their ids): none of them was there when the item came, so a
/// hole on that plane started inside the body or in the air, not on a face
/// *(mitcad#7117: two parts whose hole starts on the plane of a cut's floor
/// that a later cut makes at that place)*. A face's own feature is the first
/// of its names; one without a name may have been there. False where no
/// such face is stored.
fn only_later_faces_on_plane(
    points: &[[f64; 3]],
    normal: [f64; 3],
    faces: &[super::faces::StoredFace],
    later: &BTreeSet<i64>,
) -> bool {
    let mut there = faces
        .iter()
        .filter(|f| {
            f.plane.is_some_and(|(origin, normal_of)| {
                let plane = Plane {
                    origin,
                    normal: normal_of,
                };
                on_stored_plane(points, normal, &[plane])
            })
        })
        .peekable();
    there.peek().is_some()
        && there.all(|f| {
            f.ids
                .first()
                .and_then(|n| n.get(1))
                .is_some_and(|id| later.contains(id))
        })
}

/// The stored cylinder a hole's plane (`origin`, `normal`, metres) touches
/// on the side its normal points to, its axis across the normal and its
/// radius the plane's distance from the axis (within 0.01 mm, the
/// import's tolerance): a hole drilled into a round bar from the plane
/// tangent to its top *(the private corpus: 15 parts whose holes lie on
/// such planes, with no planar face there)*. The largest one where several
/// do, with the point where it touches the plane nearest the first
/// centre (metres) and the angle the plane's normal makes with the normal
/// of an origin plane across the cylinder's axis (radians: the nearest
/// such normal). None where no cylinder touches the plane or its axis
/// lies across every origin plane's normal.
fn tangent_cylinder(
    cylinders: &[Cylinder],
    origin: [f64; 3],
    normal: [f64; 3],
    first: [f64; 3],
) -> Option<(Cylinder, [f64; 3], f64)> {
    let c = cylinders
        .iter()
        .filter(|c| {
            let off: [f64; 3] = std::array::from_fn(|r| origin[r] - c.origin[r]);
            dot3(c.axis, normal).abs() < 1e-6 && (dot3(off, normal) - c.radius).abs() < 1e-5
        })
        .max_by(|a, b| a.radius.total_cmp(&b.radius))?;
    let along = dot3(std::array::from_fn(|r| first[r] - c.origin[r]), c.axis);
    let touch: [f64; 3] =
        std::array::from_fn(|r| c.origin[r] + c.axis[r] * along + normal[r] * c.radius);
    let unit = |k: usize| -> [f64; 3] { std::array::from_fn(|r| f64::from(u8::from(r == k))) };
    let base = (0..3)
        .map(unit)
        .filter(|e| dot3(*e, c.axis).abs() < 1e-6)
        .max_by(|a, b| dot3(*a, normal).abs().total_cmp(&dot3(*b, normal).abs()))?;
    Some((*c, touch, dot3(base, normal).clamp(-1.0, 1.0).acos()))
}

/// Of the sketches no extrusion took yet (their timeline indices, in the
/// order read), the one an extrusion whose walls tell none takes where the
/// last sketch read (`last`) is taken already: the last of them. None
/// where the last sketch read is untaken (it is the one) or none is.
fn untaken_sketch(last: Option<i64>, unused: &[i64]) -> Option<usize> {
    let taken = last.is_some_and(|l| !unused.contains(&l));
    taken.then(|| unused.len().checked_sub(1)).flatten()
}

/// Of the sketches no extrusion took yet (their names, in the order read),
/// the one an extrusion must have taken by the items after it (`later`: each
/// one's class and the sketch it has an instance of, [`shared_instance`]): an
/// instance is of a sketch taken before, so where the next item that takes a
/// sketch has an instance of one still untaken, this extrusion took it
/// *(NIST's CTC 2: a boss after a circle's sketch and an ellipse's, its walls
/// drafted later; the next boss has `Sketch2<3>`; mitcad#6526)*. None where
/// an item that may have taken a sketch itself comes first.
fn owed_sketch<'a>(
    later: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
    unused: &[&str],
) -> Option<usize> {
    for (class, instance) in later {
        match instance {
            Some(base) => {
                if let Some(k) = unused.iter().rposition(|name| *name == base) {
                    return Some(k);
                }
            }
            None if class == "moProfileFeature_c" => {}
            None => return None,
        }
    }
    None
}

/// Whether a pattern's copied features (`inputs`, timeline references)
/// hold the one that made the part's first body (the first item of
/// operation new body, no imported body before it): in the file its
/// copies merge into that body where they touch it, as every addition's
/// do, while a copy of a new body feature makes a body of its own in the
/// dump's terms *(mitcad#2929: three parts whose circular pattern of their
/// first extrusion came in as separate bodies, 1 to 8 of them)*.
fn copies_first_body(timeline: &[Value], inputs: &[Value]) -> bool {
    let first = timeline.iter().find(|t| {
        t["objectType"] == "BaseFeature" || t["detail"]["operation"] == "NewBodyFeatureOperation"
    });
    first
        .filter(|t| t["objectType"] != "BaseFeature")
        .and_then(|t| t["index"].as_i64())
        .is_some_and(|f| {
            inputs
                .iter()
                .any(|i| i["timeline_index"].as_i64() == Some(f))
        })
}

/// Whether a sketch node is a flat pattern's own (its bend lines, its
/// bounding box): the node before it, past other sketches, the pattern's
/// bends (`Flatten-<bend>`, `moUiBend_c`) and the nodes inside features
/// (dimensions, parameters), is a flat pattern (`moFlatPattern_c`,
/// `moTemplateFlatPattern_c`).
fn flat_pattern_sketch(nodes: &[Node], i: usize) -> bool {
    nodes[..i]
        .iter()
        .rev()
        .find(|n| {
            let class = n.class.as_deref().unwrap_or("");
            !(class == "moProfileFeature_c"
                || class == "moUiBend_c"
                || class.ends_with("Dim_c")
                || class.ends_with("Parameter_c")
                || n.name.starts_with("Flatten-"))
        })
        .is_some_and(|n| match n.class.as_deref() {
            Some(c) => matches!(c, "moFlatPattern_c" | "moTemplateFlatPattern_c"),
            // A flat pattern whose class stays unresolved, by its default
            // name (mitcad#5444).
            None => n.name.starts_with("Flat-Pattern"),
        })
}

/// Whether a node is a hole wizard's hole.
pub(super) fn is_hole(node: &Node) -> bool {
    match node.class.as_deref() {
        Some(c) => c == "moHoleWzd_c",
        // A hole wizard's default names: `… Hole<n>`, and for counterbores
        // and countersinks `CBORE for …<n>`, `CSK for …<n>`, a slot `…
        // Slot<n>` *(the private corpus: 11 counterbores and countersinks
        // of 241 parts with patterns whose class reference stays open)*.
        None => {
            let name = node.name.as_str();
            let mut words = name.split(' ');
            let wizard = matches!(
                (words.next(), words.next()),
                (Some("CBORE" | "CSK"), Some("for" | "SLOT"))
            );
            let slot = name.contains("Diameter") && name.contains("Slot");
            (name.contains("Hole") || wizard || slot)
                && !name.starts_with("Hole Thread")
                && !archive::parameter_name(name)
        }
    }
}

/// A slot's two end centres (sketch coordinates).
type SlotEnds = ((f64, f64), (f64, f64));

/// The slots a placement sketch's points centre (sketch coordinates): two
/// stored end axes (`axes`) a point lies midway between, the shortest
/// pairs first, each axis in one slot only (mitcad#2929: a point midway
/// between the far ends of two slots, the sketch's origin between slots
/// at +-50 mm, paired their ends across both, and the slot cuts' three
/// outlines left an island).
fn slot_pairs(points: &[(f64, f64)], axes: &[(f64, f64)]) -> Vec<SlotEnds> {
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1) < 1e-6;
    // Each pair with its length.
    let mut candidates: Vec<(f64, SlotEnds)> = Vec::new();
    for &p in points {
        for (i, &a) in axes.iter().enumerate() {
            let other = (2.0 * p.0 - a.0, 2.0 * p.1 - a.1);
            if near(a, p) {
                continue;
            }
            if let Some(&b) = axes[i + 1..].iter().find(|&&b| near(b, other)) {
                let length = (b.0 - a.0).hypot(b.1 - a.1);
                candidates.push((length, (a, b)));
            }
        }
    }
    candidates.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut out: Vec<SlotEnds> = Vec::new();
    for (_, (a, b)) in candidates {
        let used = |q: (f64, f64)| out.iter().any(|&(c1, c2)| near(c1, q) || near(c2, q));
        if !used(a) && !used(b) {
            out.push((a, b));
        }
    }
    out
}
/// A slot's cut extrusion: its timeline index and name.
type SlotCut = (i64, String);

/// A hole wizard slot as a sketch of its outline and a cut extrusion of
/// it, a counterbored one's counterbore as another pair first: at each
/// point of its placement sketch, the ends of a slot of its width are a
/// pair of stored cylinders of half its width (axes along the sketch's
/// normal) either side of the point; the outline is the slot around them
/// (two lines, two half circles) in the placement plane, cut against the
/// plane's normal (into the face, as a hole is drilled) by its depth
/// *(the private corpus: `… Diameter Slot1`, `CBORE SLOT for …`; a slot's
/// overall length is a construction line through its first point, the
/// stored cylinders' ends that length less its width apart)*. Items from
/// `index` on: (items, the cuts' timeline indices and names, the slot's last).
fn slot_items(
    name: &str,
    params: &[(String, f64)],
    placement: Option<(&Sketch, &sketch::Frame)>,
    cylinders: &[Cylinder],
    index: i64,
) -> Result<(Vec<Value>, Vec<SlotCut>), String> {
    let get = |n: &str| params.iter().find(|(p, _)| p == n).map(|(_, v)| *v);
    let width = get("Hole Dia.")
        .or(get("Thru Hole Dia."))
        .ok_or("its diameter was not read")?;
    let depth = get("Hole Depth")
        .or(get("Thru Hole Depth"))
        .ok_or("its depth was not read")?;
    let (s, frame) = placement.ok_or("its placement sketch was not read")?;
    let normal = frame.axis(2);
    let (ax, ay) = (frame.axis(0), frame.axis(1));
    let model = |x: f64, y: f64| -> [f64; 3] {
        std::array::from_fn(|r| frame.origin[r] + ax[r] * x + ay[r] * y)
    };
    let flat = |q: [f64; 3]| -> (f64, f64) {
        let w: [f64; 3] = std::array::from_fn(|r| q[r] - frame.origin[r]);
        (dot3(w, ax), dot3(w, ay))
    };
    // The slots' end centres (sketch coordinates).
    let ends_of = |radius: f64| -> Vec<SlotEnds> {
        let axes: Vec<(f64, f64)> = cylinders
            .iter()
            .filter(|c| (c.radius - radius).abs() < 1e-5 && dot3(c.axis, normal).abs() > 1.0 - 1e-6)
            .map(|c| flat(c.origin))
            .collect();
        let points: Vec<(f64, f64)> = s.points.iter().map(|p| flat(model(p.x, p.y))).collect();
        slot_pairs(&points, &axes)
    };
    let outline = |ends: &[SlotEnds], radius: f64| -> Sketch {
        let mut sk = Sketch {
            frame: Some(*frame),
            ..Default::default()
        };
        for &(c1, c2) in ends {
            let len = (c2.0 - c1.0).hypot(c2.1 - c1.1);
            let u = ((c2.0 - c1.0) / len, (c2.1 - c1.1) / len);
            let n = (-u.1 * radius, u.0 * radius);
            let base = sk.points.len();
            for (x, y) in [
                c1,
                c2,
                (c1.0 + n.0, c1.1 + n.1),
                (c1.0 - n.0, c1.1 - n.1),
                (c2.0 + n.0, c2.1 + n.1),
                (c2.0 - n.0, c2.1 - n.1),
            ] {
                sk.points.push(sketch::Point { x, y });
            }
            let (pc1, pc2, a1, b1, a2, b2) =
                (base, base + 1, base + 2, base + 3, base + 4, base + 5);
            // Counter-clockwise arcs: round c2 from b2 to a2, round c1 from
            // a1 to b1 (the outer halves).
            sk.curves.extend([
                Curve::Line { start: a1, end: a2 },
                Curve::Arc {
                    start: b2,
                    end: a2,
                    center: pc2,
                },
                Curve::Line { start: b2, end: b1 },
                Curve::Arc {
                    start: a1,
                    end: b1,
                    center: pc1,
                },
            ]);
            sk.construction.extend([false; 4]);
            sk.line_ids.extend([None; 4]);
        }
        sk
    };
    let ends = ends_of(width / 2.0);
    if ends.is_empty() {
        return Err(
            "no slot of its width lies at a point of its placement sketch in the stored bodies"
                .into(),
        );
    }
    let mut cuts: Vec<(String, Sketch, f64)> = Vec::new();
    if let (Some(bore), Some(bore_depth)) = (get("C'Bore Dia."), get("C'Bore Depth")) {
        // The counterbore's ends: those of the slot (one slot, wider).
        cuts.push((
            format!("{name} counterbore"),
            outline(&ends, bore / 2.0),
            bore_depth,
        ));
    }
    cuts.push((name.to_owned(), outline(&ends, width / 2.0), depth));
    let mut items = Vec::new();
    let mut at = index;
    let mut done: Vec<(i64, String)> = Vec::new();
    for (cut_name, sk, d) in cuts {
        items.push(json!({"index": at, "name": format!("{cut_name} outline"),
            "objectType": "Sketch", "detail": sketch_detail(&cut_name, &sk, frame)}));
        let mut detail = json!({"operation": "CutFeatureOperation", "isSolid": true,
            "profile": [{"kind": "profile", "sketch": format!("{cut_name} outline"),
                         "sketch_timeline_index": at}],
            "extentType": "OneSideFeatureExtentType",
            "extentOne": {"_type": "DistanceExtentDefinition",
                          "distance": {"kind": "parameter", "value": d * CM, "unit": "cm"}}});
        detail["_f3d_profile_loops"] = profile_loops(&sk);
        items.push(
            json!({"index": at + 1, "name": cut_name, "objectType": "ExtrudeFeature",
            "detail": detail, "_f3d": {"extrude": {"direction_vector": normal.map(|v| -v)}}}),
        );
        done.push((at + 1, cut_name));
        at += 2;
    }
    Ok((items, done))
}

/// A hole's placement from the points of a 3D sketch (model coordinates):
/// the first point on the axis of a stored cylindrical face, the plane
/// through it square to that axis, its normal the outward normal of a
/// stored planar face in that plane (the face the hole starts from), and
/// the 3D sketch's points in that plane as the sketch's. None where no
/// point lies on a stored axis in such a face's plane.
fn placement_3d(
    points: &[[f64; 3]],
    cylinders: &[Cylinder],
    faces: &[super::faces::StoredFace],
) -> Option<(Sketch, sketch::Frame)> {
    let sub = |a: [f64; 3], b: [f64; 3]| -> [f64; 3] { std::array::from_fn(|r| a[r] - b[r]) };
    let on_axis = |p: [f64; 3], c: &Cylinder| {
        let w = sub(p, c.origin);
        let along = dot3(w, c.axis);
        let off: [f64; 3] = std::array::from_fn(|r| w[r] - along * c.axis[r]);
        dot3(off, off).sqrt() < 1e-5
    };
    for &p in points {
        for c in cylinders.iter().filter(|c| on_axis(p, c)) {
            let Some(normal) = faces.iter().find_map(|f| {
                let (o, n) = f.plane?;
                (dot3(n, c.axis).abs() > 1.0 - 1e-6 && dot3(sub(p, o), n).abs() < 1e-5).then_some(n)
            }) else {
                continue;
            };
            // Axes in the plane: x along the model axis least along the
            // normal, made square to it; y the normal times x.
            let k = (0..3)
                .min_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs()))
                .unwrap_or(0);
            let mut x = [0.0; 3];
            x[k] = 1.0;
            let along = dot3(x, normal);
            let x: [f64; 3] = std::array::from_fn(|r| x[r] - along * normal[r]);
            let len = dot3(x, x).sqrt();
            let x = x.map(|v| v / len);
            let y = [
                normal[1] * x[2] - normal[2] * x[1],
                normal[2] * x[0] - normal[0] * x[2],
                normal[0] * x[1] - normal[1] * x[0],
            ];
            let frame = sketch::Frame {
                rotation: std::array::from_fn(|r| [x[r], y[r], normal[r]]),
                origin: p,
            };
            let in_plane: Vec<sketch::Point> = points
                .iter()
                .map(|&q| sub(q, p))
                .filter(|w| dot3(*w, normal).abs() < 1e-6)
                .map(|w| sketch::Point {
                    x: dot3(w, x),
                    y: dot3(w, y),
                })
                .collect();
            let s = Sketch {
                points: in_plane,
                frame: Some(frame),
                ..Default::default()
            };
            return Some((s, frame));
        }
    }
    None
}

/// Whether a node's name is one of a hole's sizes (`Thru Hole Dia.`,
/// `C'Bore Depth`, `Near C'Sink Angle`, …, and a Russian part's `Диаметр
/// сквозного отверстия`, `Глубина сквозного отверстия`), which follow its
/// sketches (mitcad#4797: a Russian part's second hole took the cut's
/// sketch after its sizes as its own, and the cut had none).
fn hole_size(name: &str) -> bool {
    ["Dia.", "Depth", "Angle"]
        .iter()
        .any(|end| name.ends_with(end))
        || archive::russian_parameter(name)
}

/// A hole size's name as the sizes are read ([`hole_detail`]): a Russian
/// part's default name as the English one it stands for, any other as it
/// is (mitcad#4797: the three through holes of a Russian sheet metal part
/// had no diameter read).
fn hole_size_name(name: &str) -> &str {
    match name {
        "Диаметр сквозного отверстия" => "Thru Hole Dia.",
        "Глубина сквозного отверстия" => "Thru Hole Depth",
        other => other,
    }
}

/// A hole's size parameters by their names (`Hole Dia.`, `C'Bore Depth`,
/// …, [`hole_size_name`]), metres or radians.
fn hole_parameters(stream: &[u8], nodes: &[Node]) -> Vec<(String, f64)> {
    nodes
        .iter()
        .filter(|n| subordinate(n) && !n.is_dimension_name())
        .filter_map(|n| {
            Some((
                hole_size_name(&n.name).to_owned(),
                archive::dimension_value(stream, n)?,
            ))
        })
        .collect()
}

/// The walls of a hole, or of a pattern of holes, on the stored bodies
/// (mm): points in the space its cylinders emptied
/// ([`super::faces::wall_points`] of the faces its feature `feature`
/// names, along `along`), where every cylinder of it runs along `along` and
/// each of its holes' axes (`centres`, metres; none for a pattern) has one
/// within its radius (`radius`, metres) and a millimetre; None else
/// (mitcad#2929: a later hole tells where it emptied material as a cut's
/// walls do).
fn hole_walls(
    faces: &[super::faces::StoredFace],
    feature: u32,
    along: [f64; 3],
    centres: &[[f64; 3]],
    radius: f64,
) -> Option<Vec<[f64; 3]>> {
    if !super::faces::cylinders_along(faces, feature, along) {
        return None;
    }
    let walls = super::faces::wall_points(faces, feature, along);
    let n = (dot3(along, along)).sqrt();
    let off_axis = |w: [f64; 3], c: [f64; 3]| {
        let d: [f64; 3] = std::array::from_fn(|i| w[i] - c[i]);
        let h = dot3(d, along) / (n * n);
        let r: [f64; 3] = std::array::from_fn(|i| d[i] - h * along[i]);
        dot3(r, r).sqrt()
    };
    let each = centres
        .iter()
        .all(|&c| walls.iter().any(|&w| off_axis(w, c) <= radius + 1e-3));
    (!walls.is_empty() && each).then(|| walls.iter().map(|p| p.map(|v| v * 1000.0)).collect())
}

/// Whether a hole wizard's hole (`feature`) was drilled along its sketch's
/// normal (`along`) and not against it, as its walls on the stored bodies
/// show: every cylinder of its own has its axis against the normal, and
/// every wall of its own lies on the side the normal points to, seen from
/// the sketch's plane (`origin`, metres). The stored axis runs against the
/// drilling, also where a later move shifted the walls *(NIST's models: the
/// axis runs along the normal on 58 of the 59 holes read, drilled against
/// it; on FTC 7's second clearance hole it runs against the normal and the
/// walls lie on the normal's side, a hole from the plate's middle plane into
/// the wall opposite the first one's, mitcad#6526)*. False where no such wall is stored or they disagree.
fn drilled_along_normal(
    faces: &[super::faces::StoredFace],
    feature: u32,
    origin: [f64; 3],
    along: [f64; 3],
) -> bool {
    /// How far past the plane a wall may lie, metres: the import's
    /// geometric tolerance, 0.01 mm (mitcad#224).
    const PAST: f64 = 1e-5;
    let mut walls = faces
        .iter()
        .filter(|f| f.ids.iter().any(|n| n.get(1) == Some(&i64::from(feature))))
        .filter_map(|f| {
            f.cone
                .filter(|c| c.half_angle == 0.0)
                .map(|c| (c.axis, &f.loops))
        })
        .peekable();
    walls.peek().is_some()
        && walls.all(|(axis, loops)| {
            let mut points = loops.iter().flatten().peekable();
            dot3(axis, along) < 0.0
                && points.peek().is_some()
                && points.all(|p| {
                    let from_plane: [f64; 3] = std::array::from_fn(|i| p[i] - origin[i]);
                    dot3(from_plane, along) > -PAST
                })
        })
}

/// A sketch's points no curve of it uses (a hole wizard's placement
/// points), each once.
fn standalone_points(s: &Sketch) -> impl Iterator<Item = &sketch::Point> {
    let used: Vec<usize> = s
        .curves
        .iter()
        .flat_map(|c| match *c {
            Curve::Line { start, end } => vec![start, end],
            Curve::Arc { start, end, center } => vec![start, end, center],
            Curve::Circle { center, seam } => vec![center, seam],
            Curve::Spline { start, end, .. } => vec![start, end],
        })
        .collect();
    s.points.iter().enumerate().filter_map(move |(k, p)| {
        let again = s.points[..k]
            .iter()
            .any(|q| (q.x - p.x).abs() < 1e-9 && (q.y - p.y).abs() < 1e-9);
        (!used.contains(&k) && !again).then_some(p)
    })
}

/// A hole wizard's hole as the dump's `HoleFeature` (see the README's
/// "Holes"): its kind and sizes from its parameters, its centres the
/// points of its placement sketch that lie on the axis of a cylindrical
/// face of the stored bodies with the hole's radius, drilled into the
/// face the sketch lies on (against the sketch's normal, or along it where
/// `along_normal` tells so, [`drilled_along_normal`]), blind to its depth.
/// One that changed nothing in the stored bodies (`failed`: it failed in the file, no hole of its sizes there, or it is suppressed
/// there) has no hole to place it by: its centres are the sketch's own
/// points, those no curve of it uses (mitcad#2929). A through hole (its
/// depth a `Thru …` size) has no drill point. Where it was cut deeper than
/// its size (`cut`, [`archive::hole_depths`]) it leaves by a round face: its
/// size is the depth where its axis meets it, short of the rest of the
/// hole's rim (mitcad#2930). Such a one comes in To Next, following the
/// bore it ends in (mitcad#6526). A blind one cut deeper than its size, no
/// drill point of it left in the stored bodies (`pointed`), was cut through:
/// it ends flat at the depth it was cut to (mitcad#6526: NIST's FTC 9's
/// twenty holes sized 1 µm short of their plate's thickness, cut to all of
/// it; a drill point there left a ring 1 µm wide round each).
#[allow(clippy::too_many_arguments)]
fn hole_detail(
    params: &[(String, f64)],
    cut: Option<&[f64]>,
    pointed: bool,
    placement: Option<(&Sketch, &sketch::Frame)>,
    cylinders: &[Cylinder],
    own: Option<u32>,
    failed: bool,
    along_normal: bool,
) -> Result<(Value, Vec<[f64; 3]>, sketch::Frame), String> {
    let get = |name: &str| params.iter().find(|(n, _)| n == name).map(|(_, v)| *v);
    let find = |pred: &dyn Fn(&str) -> bool| params.iter().find(|(n, _)| pred(n)).map(|(_, v)| *v);
    let length = |v: f64| json!({"kind": "parameter", "value": v * CM, "unit": "cm"});
    let angle = |v: f64| json!({"kind": "parameter", "value": v, "unit": "rad"});
    let mut d = json!({});
    // A counterbore's or countersink's drilled hole: its through hole, or
    // a plain or tapped hole's sizes *(the private corpus: counterbores
    // and countersinks named `Hole Dia.`, a tapped hole with a countersink
    // `Tap Drill Dia.`)*.
    let drilled = || {
        [
            ("Thru Hole Dia.", "Thru Hole Depth"),
            ("Hole Dia.", "Hole Depth"),
            ("Tap Drill Dia.", "Tap Drill Depth"),
            ("Thru Tap Drill Dia.", "Thru Tap Drill Depth"),
        ]
        .into_iter()
        .find_map(|(dia, depth)| get(dia).map(|v| (Some(v), get(depth))))
        .unwrap_or((None, None))
    };
    let (diameter, depth) = if let Some(bore) = get("C'Bore Dia.") {
        d["holeType"] = json!("CounterboreHoleType");
        d["counterboreDiameter"] = length(bore);
        d["counterboreDepth"] =
            length(get("C'Bore Depth").ok_or("its counterbore depth was not read")?);
        drilled()
    } else if let Some(sink) = find(&|n: &str| n.ends_with("C'Sink Dia.")) {
        d["holeType"] = json!("CountersinkHoleType");
        d["countersinkDiameter"] = length(sink);
        d["countersinkAngle"] = angle(
            find(&|n: &str| n.ends_with("C'Sink Angle"))
                .ok_or("its countersink angle was not read")?,
        );
        // A head clearance: the countersink lies that far below the face,
        // under a bore of its diameter (a counterdrill; the private corpus:
        // soft jaws whose screws' heads sit 10 mm deep, mitcad#2930).
        if let Some(clearance) = get("Head Clearance").filter(|v| *v > 1e-9) {
            d["holeType"] = json!("CounterdrillHoleType");
            d["counterboreDiameter"] = length(sink);
            d["counterboreDepth"] = length(clearance);
        }
        drilled()
    } else if let Some(drill) = get("Tap Drill Dia.").or(get("Thru Tap Drill Dia.")) {
        // A tapped hole: its drilled hole (the thread is cosmetic).
        d["holeType"] = json!("SimpleHoleType");
        (
            Some(drill),
            get("Tap Drill Depth").or(get("Thru Tap Drill Depth")),
        )
    } else {
        d["holeType"] = json!("SimpleHoleType");
        (
            get("Hole Dia.").or(get("Thru Hole Dia.")),
            get("Hole Depth").or(get("Thru Hole Depth")),
        )
    };
    let diameter = diameter
        .filter(|v| *v > 0.0)
        .ok_or("its diameter was not read")?;
    d["holeDiameter"] = length(diameter);
    let through = ["Thru Hole Depth", "Thru Tap Drill Depth"]
        .iter()
        .any(|name| depth.is_some() && get(name) == depth);
    let cut_through = cut.filter(|_| !through && !pointed).and_then(|cut| {
        let (first, size) = (*cut.first()?, depth?);
        cut.iter()
            .all(|c| c - size > 1e-8 && (c - first).abs() < 1e-8)
            .then_some(first)
    });
    let depth = cut_through.or(depth);
    if cut_through.is_some() {
        d["tipAngle"] = angle(std::f64::consts::PI);
    } else if let Some(tip) = get("Drill Angle").filter(|v| *v > 0.0) {
        d["tipAngle"] = angle(tip);
    } else if through {
        d["tipAngle"] = angle(std::f64::consts::PI);
    }
    // A through hole cut deeper than its size leaves by a round or an open
    // face, a bore across it: it ends where the whole of it is out of the
    // material there (MitCad's hole To Next, mitcad#6526).
    let into_bore = through
        && depth
            .zip(cut)
            .is_some_and(|(size, cut)| cut.iter().any(|c| c - size > 1e-5));
    d["extentDefinition"] = match depth.filter(|v| *v > 0.0) {
        Some(_) if into_bore => json!({"_type": "ToNextExtentDefinition"}),
        Some(v) => json!({"_type": "DistanceExtentDefinition", "distance": length(v)}),
        None => json!({"_type": "ThroughAllExtentDefinition"}),
    };
    let (s, frame) = placement.ok_or("its placement sketch was not read")?;
    let normal = frame.axis(2);
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut centres: Vec<[f64; 3]> = Vec::new();
    // Where the stored bodies name the hole's own cylinders (its feature
    // id among their faces' names), only those hold its centres: another
    // hole of its diameter (a plain hole beside countersunk ones,
    // mitcad#2930) is not one of its.
    let of_radius = |c: &&Cylinder| (c.radius - diameter / 2.0).abs() < 1e-5;
    let named: Vec<&Cylinder> = cylinders
        .iter()
        .filter(of_radius)
        .filter(|c| own.is_some() && c.features.contains(&own))
        .collect();
    let cylinders: Vec<&Cylinder> = if named.is_empty() {
        cylinders.iter().collect()
    } else {
        named
    };
    for p in &s.points {
        let q: [f64; 3] = std::array::from_fn(|r| {
            frame.rotation[r][0] * p.x + frame.rotation[r][1] * p.y + frame.origin[r]
        });
        let on_hole = cylinders.iter().any(|c| {
            let w: [f64; 3] = std::array::from_fn(|r| q[r] - c.origin[r]);
            let along = dot(w, c.axis);
            let off: [f64; 3] = std::array::from_fn(|r| w[r] - along * c.axis[r]);
            (c.radius - diameter / 2.0).abs() < 1e-5
                && dot(c.axis, normal).abs() > 1.0 - 1e-6
                && dot(off, off).sqrt() < 1e-5
        });
        if on_hole
            && !centres
                .iter()
                .any(|c| (0..3).all(|r| (c[r] - q[r]).abs() < 1e-6))
        {
            centres.push(q);
        }
    }
    if centres.is_empty() && failed {
        centres = standalone_points(s)
            .map(|p| {
                std::array::from_fn(|r| {
                    frame.rotation[r][0] * p.x + frame.rotation[r][1] * p.y + frame.origin[r]
                })
            })
            .collect();
    }
    if centres.is_empty() {
        return Err("no point of its placement sketch lies on a hole of the stored bodies".into());
    }
    let cm3 = |v: [f64; 3]| v.map(|x| x * CM);
    d["position"] = json!(cm3(centres[0]));
    d["_f3d_positions"] = json!(centres.iter().map(|c| cm3(*c)).collect::<Vec<_>>());
    // The outward normal of the face it is drilled into: against the
    // drilling.
    let outward = if along_normal {
        normal.map(|v| 0.0 - v)
    } else {
        normal
    };
    d["_ipt_direction"] = json!(outward);
    Ok((d, centres, *frame))
}

/// The own object indices of the items whose data shows them: extrusions
/// and revolutions ([`mirror::own_index`]), fillets and chamfers
/// ([`mirror::owner_index`]), looked for up to the next item that is not
/// a sketch (a copied feature's sketch follows it); (item place, index).
fn own_indices(stream: &[u8], nodes: &[Node], items: &[usize]) -> Vec<(usize, u32)> {
    items
        .iter()
        .enumerate()
        .filter_map(|(k, &i)| {
            let n = &nodes[i];
            let class = n.class.as_deref().unwrap_or("");
            if class == "moProfileFeature_c" {
                return None;
            }
            let extrusion = n.extrusion().is_some()
                || matches!(
                    class,
                    "moExtrusion_c"
                        | "moICE_c"
                        | "moRevolution_c"
                        | "moRevCut_c"
                        | "moExtruThin_c"
                        | "moBossThin_c"
                        | "moCutThin_c"
                        | "moRib_c"
                );
            let blend = class.contains("Fillet")
                || class.contains("Chamfer")
                || (class.is_empty()
                    && (n.name.starts_with("Fillet") || n.name.starts_with("Chamfer")));
            if !extrusion && !blend {
                return None;
            }
            let end = items[k + 1..]
                .iter()
                .map(|&j| &nodes[j])
                .find(|m| m.class.as_deref() != Some("moProfileFeature_c"))
                .map_or(stream.len(), |m| m.start);
            if extrusion {
                mirror::own_index(stream, n.end, end).map(|v| (k, v))
            } else {
                let feature = archive::u32_at(stream, n.end + 8).filter(|&f| f != u32::MAX)?;
                mirror::owner_index(stream, n.end, end, feature).map(|v| (k, v))
            }
        })
        .collect()
}

/// A mirror plane in the dump's form: an origin plane by name, any other
/// as a fixed plane (origin metres).
/// A mirror of bodies' detail key: its plane is a face's that the stored
/// bodies' symmetry gives (`mirror::mirror_faces`, the next one for each
/// such mirror).
const SYMMETRY_PLANE: &str = "_sldprt_plane_by_symmetry";

fn plane_reference(origin: [f64; 3], normal: [f64; 3]) -> Value {
    let axis = |i: usize| (normal[i].abs() - 1.0).abs() < 1e-9;
    let on_origin = origin.iter().all(|v| v.abs() < 1e-9);
    match [(2, "XY"), (1, "XZ"), (0, "YZ")]
        .into_iter()
        .find(|&(i, _)| on_origin && axis(i))
    {
        Some((_, name)) => {
            json!({"kind": "construction_plane", "origin": name, "timeline_index": null})
        }
        None => json!({"kind": "construction_plane", "origin": null, "timeline_index": null,
            "geometry": {"type": "Plane", "origin": origin.map(|v| v * CM), "normal": normal}}),
    }
}

/// A combine's operation (where read) and how many bodies its list holds
/// ([`combine_detail`]).
fn combine_lists(stream: &[u8], from: usize, to: usize) -> Option<(Option<u32>, usize)> {
    let to = to.min(stream.len());
    (from + 12..to.saturating_sub(14)).find_map(|q| {
        let first = archive::u32_at(stream, q)? == 1
            && archive::u16_at(stream, q + 4)? == 1
            && archive::u32_at(stream, q + 8)? == 1;
        let count = usize::from(archive::u16_at(stream, q + 12)?);
        let zeros = stream.get(q - 8..q)?.iter().all(|&b| b == 0);
        (first && zeros && (2..=64).contains(&count)).then(|| (combine_operation(stream, q), count))
    })
}

/// A combine's operation before its lists at `q` ([`combine_detail`]): the
/// u32 twelve bytes before them; in the newer layout that u32 is 0 after a
/// u16 1, and the operation is the u16 eight bytes earlier *(the private
/// corpus' three combines and the owner's test set's: `02 00 xx xx`,
/// `xx xx 01 00`, then zeros; each one's stored result one body or the
/// bodies it joins)*.
fn combine_operation(stream: &[u8], q: usize) -> Option<u32> {
    let op = archive::u32_at(stream, q.checked_sub(12)?)?;
    if op == 0 && archive::u16_at(stream, q.checked_sub(14)?)? == 1 {
        return archive::u16_at(stream, q.checked_sub(20)?).map(u32::from);
    }
    Some(op)
}

/// Whether a thicken (`moThicken_c`) fills the volume its surfaces
/// enclose (its "create solid from enclosed volume"), as its record says
/// after its stamp: two lists, each a u32 1 and a u16 count of u16 object
/// indices (one object, then its bodies), a u16 0, a u32 1, a u32, a u32
/// 3, then the flag, a u32 0 or 1 *(the private corpus: a knitted hopper's
/// thicken of 0.05 mm whose stored result is the whole enclosed volume, 1;
/// the owner's test set's thicken of a 3 mm wall, 0)*. None where the
/// record does not read so.
fn thicken_fills(stream: &[u8], from: usize, to: usize) -> Option<bool> {
    let to = to.min(stream.len());
    (from..to.saturating_sub(40)).find_map(|q| {
        if archive::u32_at(stream, q)? != 1
            || archive::u16_at(stream, q + 4)? != 1
            || archive::u32_at(stream, q + 8)? != 1
        {
            return None;
        }
        let count = usize::from(archive::u16_at(stream, q + 12)?);
        if !(1..=64).contains(&count) {
            return None;
        }
        let after = q + 14 + 2 * count;
        (archive::u16_at(stream, after)? == 0
            && archive::u32_at(stream, after + 2)? == 1
            && archive::u32_at(stream, after + 10)? == 3)
            .then(|| archive::u32_at(stream, after + 14))
            .flatten()
            .filter(|&f| f <= 1)
            .map(|f| f == 1)
    })
}

/// A combine of bodies' (`moCombineBodies_c`) detail in the dump's form: in
/// its span, after a stamp, its operation (a u32, or in the newer layout as [`combine_operation`]
/// reads it), eight zero bytes, then
/// two lists, each a u32 1 and a u16 count of u16 object indices: one
/// object, then the bodies it combines *(the private corpus: three
/// combines, each of two bodies, operation 2, the stored result one body
/// joining both)*. The reader does not tie object indices to bodies; where
/// the list holds as many bodies as the history made so far (`made`: the
/// timeline items that made them), those are its bodies, the first the
/// target. Operation 2 is a join (the stored bodies check it); the others
/// are not translated.
///
/// Where the history made another number of new bodies (copies of a pattern,
/// a mirror's), the record's last face records name them, one each, in the
/// list's order (mitcad#6526): the bodies by the items that made those faces
/// (`remove_bodies::makers_of`), `maker` the item of a feature's id.
fn combine_detail(
    stream: &[u8],
    from: usize,
    to: usize,
    made: &[i64],
    maker: &dyn Fn(u32) -> Option<i64>,
) -> Result<Value, String> {
    let (operation, count) = combine_lists(stream, from, to).ok_or("its bodies were not read")?;
    if operation != Some(2) {
        return Err(format!(
            "its operation ({}) is not translated yet",
            operation.map_or("unread".to_owned(), |o| o.to_string())
        ));
    }
    if made.len() != count {
        let named = super::faces::faces_of_records(stream, from, to);
        let bodies: Vec<Vec<i64>> = named
            .len()
            .checked_sub(count)
            .and_then(|skip| {
                named[skip..]
                    .iter()
                    .map(|key| super::remove_bodies::makers_of(key, maker))
                    .collect()
            })
            .ok_or_else(|| {
                format!(
                    "it combines {count} bodies, not all of which the history made: a feature that made one is not translated"
                )
            })?;
        return Ok(json!({
            "_bodies_by_makers": bodies,
            "operation": "JoinFeatureOperation",
            "isKeepToolBodies": false,
        }));
    }
    let body = |producer: i64| json!({"kind": "body", "objectType": "BRepBody", "_f3d": {"producer": producer}});
    Ok(json!({
        "targetBody": body(made[0]),
        "toolBodies": made[1..].iter().map(|&p| body(p)).collect::<Vec<_>>(),
        "operation": "JoinFeatureOperation",
        "isKeepToolBodies": false,
    }))
}

/// The drawn curves of the sketch at the timeline item `index`, as a path.
fn path_entities(index: i64, s: &Sketch) -> Vec<Value> {
    (0..s.curves.len())
        .filter(|k| s.construction.get(*k) != Some(&true))
        .map(|k| {
            json!({"kind": "sketch_entity", "sketch_timeline_index": index,
                   "id": format!("c{k}")})
        })
        .collect()
}

/// Who made a face, by its feature's id ([`super::surface_ops::Maker`]).
type FaceMaker<'a> = &'a dyn Fn(u32) -> Option<super::surface_ops::Maker>;

/// A point in millimetres, as the replay takes the points it compares.
fn mm3(p: [f64; 3]) -> [f64; 3] {
    p.map(|v| v * 1000.0)
}

/// The detail of the surface cut `own` whose record is `from..to`
/// (`surface_ops::cut`, mitcad#6547): the solid and the surface by the items
/// that made a face of each, and points in the material it left.
fn surface_cut_detail(
    stream: &[u8],
    (from, to): (usize, usize),
    own: u32,
    stored: &StoredFaces,
    maker: FaceMaker<'_>,
) -> Result<Value, String> {
    use super::surface_ops::{cut, kept_points, makers};
    let cut = cut(stream, from, to)?;
    let kept = kept_points(stored, own);
    if kept.is_empty() {
        return Err(
            "which side it takes away is not told: its record does not keep it, and no face it made is left on the stored bodies"
                .to_owned(),
        );
    }
    Ok(
        json!({"_solid": makers(&cut.solid, maker), "_surface": makers(&cut.surface, maker),
        "_keep_points": kept.into_iter().map(mm3).collect::<Vec<_>>()}),
    )
}

/// The detail of a scale whose record is `from..to` (`surface_ops::scale`,
/// mitcad#6547), about its body's centre of volume; `centre` (metres) where
/// that is known to lie, for the replay to take the stored body back.
fn scale_detail(
    stream: &[u8],
    (from, to): (usize, usize),
    centre: Option<[f64; 3]>,
    maker: FaceMaker<'_>,
) -> Result<Value, String> {
    let scale = super::surface_ops::scale(stream, from, to)?;
    let factor = |v: f64| json!({"kind": "parameter", "value": v, "unit": ""});
    let mut detail = json!({"_about_centre": true, "isUniform": scale.uniform});
    if scale.uniform {
        detail["scaleFactor"] = factor(scale.factors[0]);
    } else {
        for (key, v) in ["xScale", "yScale", "zScale"].iter().zip(scale.factors) {
            detail[*key] = factor(v);
        }
    }
    if let Some(body) = &scale.body {
        detail["_body"] = json!(super::surface_ops::makers(body, maker));
        detail["_surface_body"] = json!(body.surface);
    }
    if let Some(c) = centre {
        detail["_whole_centre"] = json!(mm3(c));
    }
    Ok(detail)
}

/// The detail of a trim whose record is `from..to` (`surface_ops::trim`,
/// mitcad#6547): the surface it trims with, and each trimmed one with the
/// box of the piece of it that stays.
fn trim_detail(
    stream: &[u8],
    (from, to): (usize, usize),
    maker: FaceMaker<'_>,
) -> Result<Value, String> {
    use super::surface_ops::{makers, trim};
    let trim = trim(stream, from, to)?;
    let trimmed: Vec<Value> = trim
        .trimmed
        .iter()
        .map(|(body, piece)| {
            json!({"body": makers(body, maker), "centre": mm3(piece.centre),
                   "diagonal": piece.diagonal * 1000.0})
        })
        .collect();
    Ok(json!({"_tool": makers(&trim.tool, maker), "_trimmed": trimmed}))
}

/// The detail of an extension whose record is `from..to`
/// (`surface_ops::extension`, mitcad#6547): its body, how many of its edges
/// it extends, and how far, the first of its dimensions (`dims`; the others,
/// one per edge, are 0).
fn extension_detail(
    stream: &[u8],
    (from, to): (usize, usize),
    dims: &[Option<f64>],
    maker: FaceMaker<'_>,
) -> Result<Value, String> {
    let extension = super::surface_ops::extension(stream, from, to)?;
    let distance = dims
        .first()
        .copied()
        .flatten()
        .filter(|d| *d > 0.0)
        .ok_or("how far it goes was not read")?;
    if dims[1..].iter().any(|d| *d != Some(0.0)) {
        return Err(
            "it extends its edges by distances of their own: not translated yet".to_owned(),
        );
    }
    Ok(
        json!({"_body": super::surface_ops::makers(&extension.body, maker),
        "edges": extension.edges,
        "distance": {"kind": "parameter", "value": distance * CM, "unit": "cm"}}),
    )
}

/// The extent of a surface extrusion whose record is `from..to`, in the
/// dump's form, and whether it goes along its sketch's normal (mitcad#6547):
/// one way by its depth, or half of it each way.
fn surface_extent(
    stream: &[u8],
    (from, to): (usize, usize),
    end_tag: Option<u16>,
    value_of: &dyn Fn(&str) -> Option<f64>,
) -> Result<(Value, bool), String> {
    if extents::along_direction(stream, from, to, end_tag).is_some() {
        return Err("it runs along a direction of its own: not translated yet".to_owned());
    }
    let (kind, reversed, at) =
        end_condition(stream, from, to, end_tag).ok_or("its end condition was not read")?;
    if value_of("D3").is_some() || value_of("D4").is_some() {
        return Err("it leans by a draft: not translated yet".to_owned());
    }
    let depth = value_of("D1").ok_or("its depth was not read")?;
    let distance = json!({"kind": "parameter", "value": depth * CM, "unit": "cm"});
    let both = extents::second_type(stream, at)
        .is_some_and(|second| extents::both_read(kind.into(), second, value_of("D2")));
    let extent = match kind {
        BLIND if both => return Err("it goes both ways: not translated yet".to_owned()),
        BLIND => json!({"extentType": "OneSideFeatureExtentType",
            "extentOne": {"_type": "DistanceExtentDefinition", "distance": distance}}),
        MID_PLANE => json!({"extentType": "SymmetricFeatureExtentType",
            "symmetricExtent": {"_type": "SymmetricExtentDefinition",
                "distance": distance, "isFullLength": true}}),
        _ => return Err("it does not end by a depth: not translated yet".to_owned()),
    };
    Ok((extent, !reversed))
}

/// A mirror's detail in the dump's form ([`mirror`]): the timeline items of
/// the features it copies, and its plane (an origin plane by name, any
/// other by its geometry). `placed` are the modelling features before it
/// (item place, timeline index when translated); its data lies in
/// `stream[from..to]`. Where the copied features' indices are not told
/// apart by their order, the stored faces the mirror made tell them
/// (`own`: the mirror's feature id and the stored faces): each keeps the
/// name of the face it copies after the mirror's own, with that face's
/// feature id ([`mirror::copied_by_names`]).
fn mirror_detail(
    stream: &[u8],
    nodes: &[Node],
    items: &[usize],
    placed: &[(usize, Option<i64>)],
    from: usize,
    to: usize,
    own: (u32, &[super::faces::StoredFace]),
) -> Result<Value, String> {
    let (seeds, after) =
        mirror::copied(stream, from, to).ok_or("the features it copies were not read")?;
    let (origin, normal) = mirror::plane(stream, after, to).ok_or("its plane was not read")?;
    let known = own_indices(stream, nodes, items);
    let candidates: Vec<mirror::Candidate<Option<i64>>> = placed
        .iter()
        .map(|&(order, item)| mirror::Candidate {
            order,
            index: known.iter().find(|(o, _)| *o == order).map(|(_, v)| *v),
            item,
        })
        .collect();
    let found = mirror::features(&seeds, &known, &candidates).or_else(|e| {
        let ids: Vec<Vec<Vec<i64>>> = own.1.iter().map(|f| f.ids.clone()).collect();
        let copied = mirror::copied_by_names(&ids, own.0);
        let by_names: Vec<Option<i64>> = placed
            .iter()
            .filter(|&&(order, _)| {
                items
                    .get(order)
                    .and_then(|&n| nodes.get(n))
                    .is_some_and(|n| copied.contains(&n.id))
            })
            .map(|&(_, item)| item)
            .collect();
        if by_names.is_empty() {
            Err(e)
        } else {
            Ok(by_names)
        }
    })?;
    let mut inputs: Vec<i64> = found
        .into_iter()
        .map(|t| t.ok_or("a feature it copies is not translated"))
        .collect::<Result<_, _>>()?;
    inputs.sort_unstable();
    inputs.dedup();
    let plane = plane_reference(origin, normal);
    Ok(json!({
        "inputEntities": inputs.iter()
            .map(|t| json!({"kind": "feature", "timeline_index": t}))
            .collect::<Vec<_>>(),
        "patternEntityType": "FeaturesPatternType",
        "mirrorPlane": plane,
        "isCombine": false,
    }))
}

/// The design of a configuration's feature stream, with the stored
/// bodies' faces for the holes' centres and starts.
pub fn design_with(stream: &[u8], label: &str, stored: &StoredFaces) -> Design {
    // (The dimensions users named by their numbers, mitcad#6526.)
    let (nodes, _) = super::equations::numbered(archive::nodes(stream));
    // The nodes that are tree items: not dimensions or parameters.
    let items: Vec<usize> = (0..nodes.len())
        .filter(|&i| !subordinate(&nodes[i]))
        .collect();
    let mut timeline: Vec<Value> = Vec::new();
    // The classes of the stream's dimension handles, told once for its
    // sketches (mitcad#5443).
    let handle_tags = std::cell::OnceCell::new();
    // The names of the tree's planes and axes, whose lines projected into
    // a sketch it reads as construction lines (mitcad#5448).
    let reference_names: Vec<String> = nodes
        .iter()
        .filter(|n| archive::plane_or_axis(n))
        .map(|n| n.name.clone())
        .collect();
    let mut features = Vec::new();
    let mut last_sketch: Option<LastSketch> = None;
    let mut last_modelling = None;
    let mut solid_made = false;
    // Which bodies each feature made and took (`super::bodies`).
    let body_lists = body_lists(stream, &nodes, &items);
    // The feature ids of the additions so far (`own_body`), for the
    // additions whose lists are not read.
    let mut added_ids: Vec<u32> = Vec::new();
    // Sketches a hole owns (its placement): not items of their own.
    let mut owned: Vec<usize> = Vec::new();
    // The arcs and circles of the sketches read, for the fillets.
    let mut arcs: Vec<SketchArc> = Vec::new();
    // Their lines, for the fillets whose side a later fillet took away
    // ([`super::edges::Lost`]).
    let mut lines: Vec<super::edges::SketchLine> = Vec::new();
    // The modelling features by id, for the patterns.
    let mut made: MadeById = BTreeMap::new();
    // The extrusions so far, for a face of theirs a later one goes up to.
    let mut extruded: Vec<super::made_faces::Extruded> = Vec::new();
    // The ids of the feature nodes suppressed in the configuration
    // (`archive::suppressed`): their items come in suppressed.
    let mut suppressed_ids: Vec<u32> = Vec::new();
    let mut suppressed_names: Vec<String> = Vec::new();
    // The features that changed nothing in the file (their holes are not
    // in the stored bodies): they come in suppressed, as those above.
    let mut unchanged_ids: Vec<u32> = Vec::new();
    let mut unchanged_names: Vec<String> = Vec::new();
    // The modelling features so far, for the mirrors: their place among
    // the items and their timeline index when translated.
    let mut placed: Vec<(usize, Option<i64>)> = Vec::new();
    // The imported body the history starts from, as its first item.
    let mut base_item: Option<i64> = None;
    // The extrusions' spans, and the tags by which they refer to their end
    // and start conditions' classes.
    let extrusion_spans: Vec<(usize, usize)> = items
        .iter()
        .enumerate()
        .filter(|&(_, &i)| nodes[i].extrusion().is_some())
        .map(|(k, &i)| {
            let next = items.get(k + 1).and_then(|&n| nodes.get(n));
            (nodes[i].end, next.map_or(stream.len(), |n| n.start))
        })
        .collect();
    let end_tag = end_condition_tag(stream, &extrusion_spans);
    let start_tag = super::contours::start_tag(stream, &extrusion_spans);
    // The last sketch read with its plane, for a thin extrusion's wall.
    let mut last_profile: Option<(Sketch, sketch::Frame)> = None;
    // Where the last sheet metal node starts (its thickness).
    let mut sheet_node: Option<usize> = None;
    // The contour sheet a base flange made, for its edge flanges.
    let mut sheet_base: Option<super::sheet::Base> = None;
    // The plate a base flange of a closed profile made, for its sketched
    // bends (mitcad#6212).
    let mut sheet_plate: Option<super::sheet::Plate> = None;
    // The sheet's thickness (m) its base flange (a plate or a contour)
    // made, for an extrusion whose depth is linked to it (`linked_depth`).
    let mut sheet_thickness: Option<f64> = None;
    // The sketches read since an extrusion or revolution last took one,
    // none of them taken yet (two sketches before two cuts).
    let mut unused: Vec<(LastSketch, (Sketch, sketch::Frame))> = Vec::new();
    // The sketches read by their feature ids (timeline index, name, the
    // sketch), and the helices' and composite curves' paths: for sweeps.
    let mut sketches_by_id: Vec<(u32, i64, String, Sketch)> = Vec::new();
    // Where each of them lies.
    let mut sketch_frames: Vec<sketch::Frame> = Vec::new();
    // Each sketch read with its plane: its timeline index, its span (from
    // its node's name to the next item) and its feature id, where a first
    // use of it keeps the regions or contours it takes (`contours`,
    // mitcad#5200).
    let mut sketch_spans: Vec<(i64, usize, usize, u32)> = Vec::new();
    // The sketches a later feature uses too (its instance node names them).
    let shared_sketches: Vec<&str> = nodes
        .iter()
        .filter_map(|n| shared_instance(&n.name))
        .collect();
    let mut curve_paths: Vec<(u32, Result<Value, String>)> = Vec::new();
    // The moves of the part's one body as a whole, and the stored faces as
    // they lay before each, for the items up to it (`moves::taken_back`,
    // mitcad#6526).
    let mut before_moves: Vec<(usize, StoredFaces)> = Vec::new();
    // The body's centre of volume where it lay after the item looked at, as
    // long as only moves and scales of it as a whole follow; and per scale
    // about it, that centre (mitcad#6547).
    let mut centre = stored.centre.filter(|_| stored.bodies.len() == 1);
    let mut scale_centres: Vec<(usize, [f64; 3])> = Vec::new();
    for (k, &i) in items.iter().enumerate().rev() {
        let node = &nodes[i];
        if archive::suppressed(stream, node) {
            continue;
        }
        let end = items
            .get(k + 1)
            .and_then(|&n| nodes.get(n))
            .map_or(stream.len(), |n| n.start);
        match node.class.as_deref().unwrap_or("") {
            "moMoveCopyBody_c" => {
                let moved =
                    super::moves::whole_move(stream, node.end, end, &stored.bodies, node.id);
                centre = moved
                    .zip(centre)
                    .map(|(m, c)| super::moves::point_back(&m, c));
                if let Some(moved) = moved {
                    let after = before_moves.last().map_or(stored, |(_, s)| s);
                    let before = super::moves::taken_back(after, &moved);
                    before_moves.push((k, before));
                }
            }
            "moScale_c" => {
                // (One with factors of its own along each axis turns the
                // faces into others: those before it are not taken back.)
                let factor = super::surface_ops::scale(stream, node.end, end)
                    .ok()
                    .filter(|s| s.uniform)
                    .map(|s| s.factors[0]);
                centre = centre.filter(|_| factor.is_some());
                if let (Some(factor), Some(c)) = (factor, centre) {
                    let after = before_moves.last().map_or(stored, |(_, s)| s);
                    let before = super::moves::scaled_back(after, c, factor);
                    before_moves.push((k, before));
                    scale_centres.push((k, c));
                }
            }
            "moProfileFeature_c" => {}
            class if passive(class) || (class.is_empty() && archive::passive_name(&node.name)) => {}
            // It changes the body: its centre before it is not known.
            _ => centre = None,
        }
    }
    let final_faces = stored;
    // The moves of faces, each by its record: a face is named where it lay
    // before its move, back from where the later ones left it (mitcad#6526).
    let face_moves: Vec<(usize, Result<super::move_face::Moved, String>)> = items
        .iter()
        .enumerate()
        .filter(|&(_, &i)| nodes[i].class.as_deref() == Some("moMoveFace_c"))
        .map(|(k, &i)| {
            let next = items.get(k + 1).copied().unwrap_or(nodes.len());
            let end = nodes.get(next).map_or(stream.len(), |n| n.start);
            let first = dimensions(&nodes, i, next).first().and_then(|d| {
                let points = archive::measured_offset(stream, d)?;
                Some((points, archive::dimension_value(stream, d)?))
            });
            let moved = super::move_face::read(stream, nodes[i].end, end, first).map(|mut m| {
                m.suppressed = archive::suppressed(stream, &nodes[i]);
                m
            });
            (k, moved)
        })
        .collect();
    for (k, &i) in items.iter().enumerate() {
        // (The moves run from the last one back: the last of those after
        // this item is the first one it stands before.)
        let stored = before_moves
            .iter()
            .rfind(|(m, _)| k < *m)
            .map_or(final_faces, |(_, s)| s);
        let node = &nodes[i];
        let next = items.get(k + 1).copied().unwrap_or(nodes.len());
        let span_end = nodes.get(next).map_or(stream.len(), |n| n.start);
        let class = node.class.as_deref().unwrap_or("");
        let index = timeline.len() as i64;
        // The bodies a cut cuts, where it leaves others alone.
        let scope_of = |placed: &[(usize, Option<i64>)], timeline: &[Value]| {
            bodies_began(&body_lists.scope(k)?, placed, timeline)
        };
        if owned.contains(&i) {
            continue;
        }
        if archive::suppressed(stream, node) {
            suppressed_ids.push(node.id);
            suppressed_names.push(node.name.clone());
        }
        if is_hole(node) {
            // Its sketches follow it; its parameters follow them.
            let mut j = k + 1;
            let mut placement = None;
            // The node before the next sketch: the hole, then its last sketch.
            let mut before = i;
            // Its cosmetic threads met between its sketches.
            let mut threads_between: Vec<&Node> = Vec::new();
            // The points of a 3D sketch it is placed on (model coordinates).
            let mut points_3d: Vec<[f64; 3]> = Vec::new();
            let default_sketch = |name: &str| {
                name.strip_prefix("Sketch")
                    .or_else(|| name.strip_prefix("3DSketch"))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            };
            while let Some(&s) = items.get(j) {
                let sn = &nodes[s];
                // A tapped hole's cosmetic threads between its two sketches
                // *(the private corpus: `Hole Thread4`, or two threads,
                // between a tapped hole's sketches, its sizes after the
                // second; 5 tapped holes)*.
                let thread = |n: usize| nodes[n].name.starts_with("Hole Thread");
                if thread(s) {
                    let run = items[j..].iter().take_while(|&&n| thread(n)).count();
                    if items
                        .get(j + run)
                        .is_some_and(|&n| default_sketch(&nodes[n].name))
                    {
                        threads_between.extend(items[j..j + run].iter().map(|&n| &nodes[n]));
                        j += run;
                        continue;
                    }
                }
                // The hole's sizes close its sketches: a sketch after them
                // is the next feature's *(the private corpus: a cut's slot
                // sketch right after a hole's `Thru Hole Depth`, read as the
                // hole's, left the cut with an earlier sketch)*.
                if nodes
                    .get(before + 1..s)
                    .is_some_and(|between| between.iter().any(|n| hole_size(&n.name)))
                {
                    break;
                }
                let s_end = items
                    .get(j + 1)
                    .and_then(|&n| nodes.get(n))
                    .map_or(stream.len(), |n| n.start);
                let sk = sketch::read(stream, sn.end, s_end);
                // A sketch whose class reference stays open (or is tied to
                // another class): by its plane, or by its default name (a
                // hole's second sketch, often
                // without a plane read, before the hole's sizes *(the
                // private corpus: the tapped, counterbore and countersink
                // holes of 8 patterned lab parts)*; a 3D sketch `3DSketch1`
                // first *(the private corpus: the counterbores and the hole
                // of a part placed on 3D sketches)*).
                let default_name = default_sketch(&sn.name);
                let is_sketch = sn.class.as_deref() == Some("moProfileFeature_c")
                    || default_name
                    || (sn.class.is_none() && sk.frame.is_some());
                if !is_sketch {
                    break;
                }
                if sn.name.starts_with("3DSketch")
                    || sn.class.as_deref() == Some("mo3DProfileFeature_c")
                {
                    points_3d.extend(sketch::points_3d(stream, sn.end, s_end));
                }
                if placement.is_none()
                    && !sk.points.is_empty()
                    && let Some(f) = sk.frame
                {
                    placement = Some((sk, f));
                }
                owned.push(s);
                before = s;
                j += 1;
            }
            // Placed on a 3D sketch, its other sketch its profile: the 3D
            // sketch's points, on the plane square to a stored hole's axis.
            if let Some(p) = placement_3d(&points_3d, &stored.cylinders, &stored.faces) {
                placement = Some(p);
            }
            let region_end = items.get(j).copied().unwrap_or(nodes.len());
            // A hole's own suppression flag is not read (other data takes
            // its place); a tapped hole's cosmetic threads, which follow
            // it, carry it: suppressed all, the hole is *(the private
            // corpus: 9 tapped holes, none named by a stored face)*.
            let mut threads: Vec<&Node> = items[j..]
                .iter()
                .map(|&t| &nodes[t])
                .take_while(|t| {
                    t.name.starts_with("Hole Thread")
                        || t.class.as_deref() == Some("moCosmeticThread_c")
                })
                .collect();
            threads.extend(threads_between);
            // Its own flag after its sizes (`archive::hole_suppressed`).
            let data_end = nodes.get(region_end).map_or(stream.len(), |n| n.start);
            if archive::hole_suppressed(stream, node.end, data_end) == Some(true)
                && !suppressed_ids.contains(&node.id)
            {
                suppressed_ids.push(node.id);
                suppressed_names.push(node.name.clone());
            }
            if !threads.is_empty()
                && threads.iter().all(|t| archive::suppressed(stream, t))
                && !suppressed_ids.contains(&node.id)
            {
                suppressed_ids.push(node.id);
                suppressed_names.push(node.name.clone());
            }
            let params = hole_parameters(stream, &nodes[i + 1..region_end]);
            if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
                eprintln!(
                    "sldprt: {} sizes {params:?}, nodes {:?}",
                    node.name,
                    nodes[i + 1..region_end]
                        .iter()
                        .map(|n| (n.name.as_str(), n.class.as_deref()))
                        .collect::<Vec<_>>()
                );
            }
            // None of its sizes is the radius of a stored cylinder, the
            // stored bodies placed where they lie: its holes are not in
            // them, it changed nothing in the file (it failed there). It
            // comes in suppressed *(the private corpus: a tapped hole and
            // its circular pattern on a disk whose stored body has no
            // hole, nothing suppressed; a multi-configuration part's
            // holes)*.
            let absent = !stored.moved_bodies
                && params
                    .iter()
                    .filter(|(n, _)| n.ends_with("Dia."))
                    .all(|(_, d)| {
                        !stored
                            .cylinders
                            .iter()
                            .any(|c| (c.radius - d / 2.0).abs() < 1e-5)
                    })
                && params.iter().any(|(n, _)| n.ends_with("Dia."));
            // One suppressed in the file has no hole in the stored bodies
            // either: placed by its sketch's own points as one that failed,
            // it comes in suppressed with its definition *(the private
            // corpus: four parts' suppressed tapped and countersunk holes,
            // left out of the history before)*.
            let suppressed_here = suppressed_ids.contains(&node.id);
            let cut = archive::hole_depths(stream, node.end, data_end);
            if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
                eprintln!("sldprt: {} cut to {cut:?} at its points", node.name);
            }
            // Whether the stored bodies keep the cone of its drill point.
            let pointed =
                params
                    .iter()
                    .find(|(n, _)| n == "Drill Angle")
                    .is_some_and(|(_, tip)| {
                        stored.faces.iter().any(|f| {
                            f.ids.iter().any(|n| n.get(1) == Some(&i64::from(node.id)))
                                && f.cone
                                    .is_some_and(|c| (c.half_angle.abs() - tip / 2.0).abs() < 1e-6)
                        })
                    });
            let along_normal = placement.as_ref().is_some_and(|(_, f)| {
                node.id != u32::MAX
                    && drilled_along_normal(&stored.faces, node.id, f.origin, f.axis(2))
            });
            if along_normal && std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
                eprintln!("sldprt: {} drilled along its sketch's normal", node.name);
            }
            let detail = hole_detail(
                &params,
                cut.as_deref(),
                pointed,
                placement.as_ref().map(|(s, f)| (s, f)),
                &stored.cylinders,
                Some(node.id).filter(|&i| i != u32::MAX),
                absent || suppressed_here,
                along_normal,
            );
            // A slot made with the hole wizard: MitCad's hole has no slot
            // (`features::hole`) *(the private corpus: `… Diameter Slot1`,
            // `CBORE SLOT for …`, 4 of 241 parts with patterns)*.
            let slot = node.name.split(' ').any(|w| {
                w.eq_ignore_ascii_case("slot")
                    || w.strip_prefix("Slot")
                        .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
            });
            // MitCad's hole makes no slots: its outline cut (`slot_items`).
            if slot {
                let result = if solid_made {
                    slot_items(
                        &node.name,
                        &params,
                        placement.as_ref().map(|(s, f)| (s, f)),
                        &stored.cylinders,
                        index,
                    )
                } else {
                    Err("there is no body to drill".to_owned())
                };
                let translated = result.and_then(|(items, mut cuts)| {
                    let (last, _) = cuts.pop().ok_or("no slot was read")?;
                    timeline.extend(items);
                    last_modelling = Some(last);
                    Ok((last, cuts))
                });
                remember(
                    &mut made,
                    node,
                    translated
                        .as_ref()
                        .ok()
                        .map(|(i, _)| (*i, "ExtrudeFeature")),
                );
                // A pattern of it copies its counterbore's cut too.
                if let (Ok((_, before)), Some(Some(m))) = (&translated, made.get_mut(&node.id)) {
                    m.before = before.clone();
                }
                placed.push((k, last_modelling.filter(|_| translated.is_ok())));
                features.push(Feature {
                    name: node.name.clone(),
                    kind: Kind::Hole,
                    translated: translated.is_ok(),
                    notes: translated.err().into_iter().collect(),
                });
                continue;
            }
            // (Its centres were its sketch's own points: suppressed with
            // its definition, as it failed in the file.)
            // (One suppressed whose sizes are no stored cylinder's is
            // marked failed as before: its definition need not build.)
            let failed_in_file = absent && detail.is_ok();
            let detail = match detail {
                Err(e) if absent && !slot => {
                    unchanged_ids.push(node.id);
                    unchanged_names.push(node.name.clone());
                    suppressed_names.push(node.name.clone());
                    Err(format!("{UNCHANGED} ({e})"))
                }
                other => other,
            };
            let translated = match detail {
                Ok((mut d, centres, frame)) if solid_made => {
                    d["operation"] = json!("CutFeatureOperation");
                    // Its walls on the stored bodies, where every hole of
                    // it has one: where it emptied material, for the
                    // regions of earlier items (mitcad#2929).
                    let radius = d["holeDiameter"]["value"].as_f64().map(|v| v / CM / 2.0);
                    if let Some(walls) = radius.and_then(|r| {
                        hole_walls(&stored.faces, node.id, frame.axis(2), &centres, r)
                    }) {
                        d["_cut_wall_points"] = json!(walls);
                    }
                    let mut index = index;
                    // A hole that does not start on a planar face (one
                    // drilled into a cylinder from a tangent plane) starts
                    // on its sketch's plane, as a construction plane.
                    let later = ids_after(&nodes, region_end);
                    if !on_stored_plane(&centres, frame.axis(2), &stored.planes)
                        || only_later_faces_on_plane(&centres, frame.axis(2), &stored.faces, &later)
                    {
                        // Where the hole was placed on a face a later
                        // feature took away (a counterbore on a block's top
                        // that a later cut lowered), the plane lies on that
                        // face when the hole comes: given as offset 0 from
                        // the plane at its place, which the replay takes as
                        // the planar face there at that point of the history
                        // (else, a hole into a cylinder, the plane as it is)
                        // *(mitcad#2929: 24 parts' hole wizard planes came in
                        // as fixed planes, the faces they lay on gone from
                        // the final bodies)*.
                        let origin = frame.origin.map(|v| v * CM);
                        // A plane tangent to a round bar's top: tangent to
                        // that cylindrical face, the angle from an origin
                        // plane, which the replay finds (mitcad#2929).
                        let first = centres.first().copied().unwrap_or(frame.origin);
                        let definition = match tangent_cylinder(
                            &stored.cylinders,
                            frame.origin,
                            frame.axis(2),
                            first,
                        ) {
                            Some((c, touch, angle)) => json!({
                                "_type": "ConstructionPlaneTangentDefinition",
                                "tangentFace": {"kind": "face", "objectType": "BRepFace",
                                    "point_on_face": touch.map(|v| v * CM),
                                    "geometry": {"type": "Cylinder",
                                        "origin": c.origin.map(|v| v * CM), "axis": c.axis,
                                        "radius": c.radius * CM}},
                                "angle": {"kind": "parameter", "value": angle, "unit": "rad"}}),
                            None => json!({"_type": "ConstructionPlaneOffsetDefinition",
                                "offset": {"kind": "parameter", "value": 0.0, "unit": "cm"},
                                "planarEntity": {"kind": "construction_plane",
                                    "origin": null, "timeline_index": null,
                                    "geometry": {"type": "Plane", "origin": origin,
                                        "normal": frame.axis(2)}}}),
                        };
                        timeline.push(json!({"index": index,
                            "name": format!("{} plane", node.name),
                            "objectType": "ConstructionPlane",
                            "detail": {"geometry": {"type": "Plane",
                                "origin": origin,
                                "normal": frame.axis(2), "uDirection": frame.axis(0)},
                                "definition": definition}}));
                        d["holePositionDefinition"] = json!({
                            "_type": "PlaneAndOffsetsHolePositionDefinition",
                            "planarEntity": {"kind": "construction_plane",
                                             "origin": null, "timeline_index": index}});
                        index += 1;
                    }
                    let mut item = json!({"index": index, "name": node.name,
                        "objectType": "HoleFeature", "detail": d});
                    if failed_in_file {
                        item["isSuppressed"] = json!(true);
                        item["healthState"] = json!(FAILED_IN_FILE);
                        unchanged_ids.push(node.id);
                    }
                    timeline.push(item);
                    last_modelling = Some(index);
                    Ok(index)
                }
                Ok(_) => Err("there is no body to drill".to_owned()),
                Err(e) => Err(e),
            };
            remember(
                &mut made,
                node,
                translated.as_ref().ok().map(|&i| (i, "HoleFeature")),
            );
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Hole,
                translated: translated.is_ok(),
                notes: match translated {
                    Ok(_) if failed_in_file => vec![UNCHANGED.to_owned()],
                    Ok(_) => Vec::new(),
                    Err(e) => vec![e],
                },
            });
            continue;
        }
        // A renamed sketch whose class reference stays open: its span holds
        // a sketch's plane and points.
        let unnamed_sketch = class.is_empty() && {
            let s = sketch::read(stream, node.end, span_end);
            s.frame.is_some() && !s.points.is_empty()
        };
        // The flat pattern's own sketches (its bend lines and bounding box)
        // change no body in the folded state the stored bodies keep: no
        // feature (mitcad#2929).
        if class == "moProfileFeature_c" && flat_pattern_sketch(&nodes, i) {
            continue;
        }
        if class == "moProfileFeature_c" || unnamed_sketch {
            // A picture placed in the sketch (`Sketch Picture3`) is a node
            // of its own between the sketch's name and its geometry: the
            // sketch's span runs past it *(the private corpus: four copies
            // of a plate whose cut's sketch holds a picture)*.
            let picture = |n: &Node| {
                n.class.as_deref() == Some("moSketchBitmap_c")
                    || (n.class.is_none()
                        && n.name
                            .strip_prefix("Sketch")
                            .is_some_and(|rest| rest.starts_with(" Picture")))
            };
            let after = items[k + 1..]
                .iter()
                .find(|&&n| !picture(&nodes[n]))
                .copied()
                .unwrap_or(nodes.len());
            let sketch_end = nodes.get(after).map_or(stream.len(), |n| n.start);
            let mut s = sketch::read_with(stream, node.end, sketch_end, &reference_names);
            // A sketch on a face whose axes are turned: the face's own frame
            // where more of its curves lie on the stored bodies so
            // (`fit_on_stored`).
            // Where as many lie on them either way, the face's own frame if
            // the sketch lies over the stored face so and beside it with the
            // turn ([`beside_its_face`]).
            if let (Some(turned), Some(unturned)) = (s.frame, s.unturned) {
                let (own, with) = (
                    fit_on_stored(&s, &unturned, stored),
                    fit_on_stored(&s, &turned, stored),
                );
                if own > with || own == with && beside_its_face(&s, &turned, &unturned, stored) {
                    s.frame = Some(unturned);
                }
            }
            let mut notes = Vec::new();
            if s.unread > 0 {
                notes.push(format!(
                    "{} of its entities are not read (splines, ellipses, texts)",
                    s.unread
                ));
            }
            if s.inconsistent > 0 {
                notes.push(format!(
                    "{} of its curves were left out: their points do not agree",
                    s.inconsistent
                ));
            }
            let translated = match s.frame {
                Some(frame) => {
                    arcs.extend(sketch_arcs(&s, &frame));
                    lines.extend(sketch_lines(&s, &frame));
                    let mut detail = sketch_detail(&node.name, &s, &frame);
                    // A model stream's sketch: its driving dimensions and
                    // the relations they need (mitcad#5441).
                    if archive::model_stream(stream) {
                        let (dims, constraints) = super::dims::older_sketch(
                            stream,
                            &nodes[i + 1..after.max(i + 1)],
                            node.end,
                            sketch_end,
                            &s,
                            &node.name,
                        );
                        detail["counts"]["dimensions"] = json!(dims.len());
                        detail["counts"]["constraints"] = json!(constraints.len());
                        detail["dimensions"] = Value::Array(dims);
                        detail["constraints"] = Value::Array(constraints);
                    } else {
                        // A feature stream's sketch: the same, read from
                        // the newer layout (mitcad#5443).
                        let tags = handle_tags.get_or_init(|| super::dims::tags(stream, &nodes));
                        let (dims, constraints) = super::dims::feature_sketch(
                            stream,
                            tags,
                            &nodes[i + 1..after.max(i + 1)],
                            node.end,
                            sketch_end,
                            &s,
                            &node.name,
                        );
                        detail["counts"]["dimensions"] = json!(dims.len());
                        detail["counts"]["constraints"] = json!(constraints.len());
                        detail["dimensions"] = Value::Array(dims);
                        detail["constraints"] = Value::Array(constraints);
                    }
                    timeline.push(json!({"index": index, "name": node.name,
                        "objectType": "Sketch",
                        "detail": detail}));
                    last_sketch =
                        Some((index, node.name.clone(), frame.axis(2), s.line_ids.clone()));
                    last_profile = Some((s.clone(), frame));
                    if let Some(l) = &last_sketch {
                        unused.push((l.clone(), (s.clone(), frame)));
                    }
                    if let Some(id) = archive::u32_at(stream, node.end + 8) {
                        sketches_by_id.push((id, index, node.name.clone(), s.clone()));
                        sketch_frames.push(frame);
                        sketch_spans.push((index, node.end, sketch_end, id));
                    }
                    true
                }
                None => {
                    notes.push("its plane was not read".to_owned());
                    last_sketch = None;
                    last_profile = None;
                    false
                }
            };
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Sketch,
                translated,
                notes,
            });
            continue;
        }
        let is_revolve = matches!(class, "moRevolution_c" | "moRevCut_c");
        // A thin extrusion (a wall along the profile) has an extrusion's
        // code, a cutting one too. An adding one is `moBossThin_c` in some
        // saves, its wall's dimensions (`D5`, `D6`, `D7`) as
        // `moExtruThin_c`'s *(the private corpus: a part with one of each,
        // the first came in as a solid extrusion, mitcad#2930)*.
        let thin = matches!(class, "moExtruThin_c" | "moBossThin_c" | "moCutThin_c");
        if let Some(cut) = node.extrusion().filter(|_| !is_revolve) {
            // A cutting thin extrusion keeps the adding code.
            let cut = cut || class == "moCutThin_c";
            // A sketch an earlier feature used too: the extrusion's
            // instance of it (`Sketch2<3>`) is the next node, and the
            // extrusion's own dimensions and end condition lie in that
            // node's span; its profile is the sketch itself. (The instance
            // is no tree item of its own, `subordinate`: it lies among the
            // nodes before the next item, which ends its span.)
            let instance = (i + 1..next).find(|&j| shared_instance(&nodes[j].name).is_some());
            let shared = instance.and_then(|j| {
                let base = shared_instance(&nodes[j].name)?;
                let (sketch_id, sketch_index, name, s) =
                    sketches_by_id.iter().rev().find(|e| e.2 == base)?;
                let frame = s.frame?;
                let after = next;
                Some((
                    j,
                    after,
                    (
                        *sketch_index,
                        name.clone(),
                        frame.axis(2),
                        s.line_ids.clone(),
                    ),
                    (s.clone(), frame),
                    *sketch_id,
                ))
            });
            // Its dimensions and end condition over its own span and the
            // instance's (a cut may keep its depth in its own).
            let (dims_from, dims_to, end_from, end_to) = (i, next, node.end, span_end);
            // Of two or more sketches no extrusion took yet, the one its
            // own walls on the stored bodies lie over (`walls_over`); else
            // the last one read.
            let over = if shared.is_none() && unused.len() > 1 {
                let hits: Vec<usize> = unused
                    .iter()
                    .map(|(l, (s, f))| {
                        let walls = super::faces::wall_points(&stored.faces, node.id, l.2);
                        let over = walls_over(s, f, &walls);
                        if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
                            eprintln!(
                                "sldprt: {} over {}: {over} of {} wall points",
                                node.name,
                                l.1,
                                walls.len()
                            );
                        }
                        over
                    })
                    .collect();
                let best = hits.iter().copied().max().unwrap_or(0);
                // The last one among the best, as before where none tells.
                (best > 0)
                    .then(|| hits.iter().rposition(|&h| h == best))
                    .flatten()
            } else {
                None
            };
            // Where the last sketch read is taken already (an earlier
            // extrusion's walls lay over it) and none tells, the last one
            // no extrusion took: a feature that takes a sketch another one
            // took has an instance of it (`shared`) *(mitcad#2929: a block's
            // two cuts after two sketches, the first one's walls over the
            // second sketch: the next cut took that sketch again and cut
            // into its hole, the first sketch left unused)*.
            let unused_indices: Vec<i64> = unused.iter().map(|(u, _)| u.0).collect();
            // Before that, the one the next extrusion has an instance of
            // ([`owed_sketch`]).
            let over = over.or_else(|| {
                if shared.is_some() || unused.len() < 2 {
                    return None;
                }
                let names: Vec<&str> = unused.iter().map(|(u, _)| u.1.as_str()).collect();
                let later = (k + 1..items.len()).map(|m| {
                    let end = items.get(m + 1).copied().unwrap_or(nodes.len());
                    (
                        nodes[items[m]].class.as_deref().unwrap_or(""),
                        nodes[items[m] + 1..end]
                            .iter()
                            .find_map(|n| shared_instance(&n.name)),
                    )
                });
                owed_sketch(later, &names)
            });
            let over = over.or_else(|| {
                shared
                    .is_none()
                    .then(|| untaken_sketch(last_sketch.as_ref().map(|l| l.0), &unused_indices))
                    .flatten()
            });
            let used_sketch: Option<LastSketch> = match (&shared, over) {
                (Some((_, _, s, ..)), _) => Some(s.clone()),
                (None, Some(k)) => Some(unused[k].0.clone()),
                (None, None) => last_sketch.clone(),
            };
            let used_profile: Option<(Sketch, sketch::Frame)> = match (&shared, over) {
                (Some((_, _, _, p, _)), _) => Some(p.clone()),
                (None, Some(k)) => Some(unused[k].1.clone()),
                (None, None) => last_profile.clone(),
            };
            // The regions or contours it takes, as the file lists them in a
            // chooser (`contours`, mitcad#5199, mitcad#5200): a later use of
            // a shared sketch after its instance node, a first use in the
            // span of its sketch, read right before it. Ok the detail's key,
            // what it holds and its value; Err why they do not read; None
            // where no chooser lists any (the whole sketch).
            let listed_span: Option<(usize, usize, u32)> = match &shared {
                Some((j, _, _, _, sketch_id)) => Some((nodes[*j].start, span_end, *sketch_id)),
                None => used_sketch.as_ref().and_then(|u| {
                    sketch_spans
                        .iter()
                        .rev()
                        .find(|e| e.0 == u.0)
                        .filter(|e| e.2 == node.start)
                        .map(|e| (e.1, e.2, e.3))
                }),
            };
            // A later use whose chooser lists contours besides regions that
            // read keeps its regions as they are, as it did before
            // mitcad#5733 (a sign's band cut: its regions are the band, its
            // contours regions the stored bodies need not show emptied);
            // how many contours it lists besides them is kept for the
            // corpus' counts (`_profile_listed_contours_besides`) and the
            // trace names them. The regions those contours bound go to the
            // replay (`_profile_listed_contours`, mitcad#5769), which adds
            // them where the stored bodies agree with them, checking those
            // regions only (the sign's letters cut: its three contours are
            // the three regions it empties besides its 23 letters).
            let mut contours_besides = 0usize;
            let mut contours_besides_loops: Option<Value> = None;
            let listed_regions: Option<Result<super::contours::Taken, String>> = listed_span
                .and_then(|(from, to, id)| {
                    let chosen = super::contours::chooser(stream, from, to, id)?;
                    let (s, _) = used_profile.as_ref()?;
                    let both = super::contours::taken(s, &chosen);
                    if shared.is_some()
                        && matches!(&both, Ok(t) if t.kind == "regions_and_contours")
                    {
                        contours_besides = chosen.contours.len();
                        contours_besides_loops =
                            super::contours::contour_profiles(s, &chosen.contours).ok();
                        let alone = super::contours::Chooser {
                            regions: chosen.regions.clone(),
                            contours: Vec::new(),
                        };
                        return Some(super::contours::taken(s, &alone));
                    }
                    Some(both)
                });
            // A first use's last list where it holds the first's regions and
            // more: the replay takes it instead of the first where the
            // stored bodies agree with both (`_profile_listed_fuller`,
            // mitcad#2930). Where it lists others, the replay takes it where
            // they agree with it and not with the first
            // (`_profile_listed_last`, mitcad#6526).
            let last_list: Option<(super::contours::Taken, super::contours::Last)> = listed_span
                .filter(|_| shared.is_none())
                .and_then(|(from, to, id)| {
                    let (s, _) = used_profile.as_ref()?;
                    let (last, how) = super::contours::last_list(stream, from, to, id)?;
                    Some((super::contours::taken(s, &last).ok()?, how))
                });
            // Taken as the file's own choice as it is only where a later use
            // of a shared sketch lists regions that read by their edges
            // (mitcad#5199). The other readings (a first use's regions, a
            // list of contours, regions read by points or boxes) go to the
            // replay, which takes them where the stored bodies agree
            // (`_profile_listed_check`, mitcad#5499; taken unchecked, they
            // lost 16 of 41 corpus parts that replayed, mitcad#5200:
            // stale boxes, contours whose regions the stored bodies do not
            // show emptied, and the stored bodies' choices they turned off).
            let listed_taken =
                shared.is_some() && matches!(&listed_regions, Some(Ok(t)) if t.kind == "regions");
            if std::env::var_os("MITCAD_IMPORT_TRACE").is_some()
                && let Some(regions) = &listed_regions
            {
                let use_ = if shared.is_some() {
                    "later use"
                } else {
                    "first use"
                };
                // Every chooser of its span as the file keeps it (mitcad#5733:
                // which item's list names a region the stored bodies show
                // emptied): per region its listed edges' own segment ids,
                // per contour its segment ids; the extrusion takes the
                // first.
                if let Some((from, to, id)) = listed_span {
                    for (k, (at, c)) in super::contours::choosers(stream, from, to, id)
                        .iter()
                        .enumerate()
                    {
                        let each: Vec<String> = c
                            .regions
                            .iter()
                            .map(|r| {
                                let own: Vec<String> =
                                    r.edges.iter().map(|e| e.own.to_string()).collect();
                                format!(
                                    "[{} edges: {}{}{}]",
                                    r.edges.len(),
                                    own.join(" "),
                                    if r.bounds.is_some() { "; a box" } else { "" },
                                    if r.on_face {
                                        "; edges of the face under the sketch"
                                    } else {
                                        ""
                                    }
                                )
                            })
                            .collect();
                        let contours: Vec<String> = c
                            .contours
                            .iter()
                            .map(|ids| {
                                let ids: Vec<String> = ids.iter().map(u32::to_string).collect();
                                format!("[{}]", ids.join(" "))
                            })
                            .collect();
                        eprintln!(
                            "sldprt: {}: what it lists ({use_}), chooser {} of its span ({} bytes in{}): {} regions {}, {} contours {}",
                            node.name,
                            k + 1,
                            at - from,
                            if k == 0 { ", the one taken" } else { "" },
                            c.regions.len(),
                            each.join(" "),
                            c.contours.len(),
                            contours.join(" "),
                        );
                    }
                }
                match regions {
                    Ok(t) => eprintln!(
                        "sldprt: {}: the {} it lists ({use_}) read from the file: {} profiles {}, {}{}",
                        node.name,
                        t.kind,
                        t.value.as_array().map_or(0, Vec::len),
                        t.value,
                        if listed_taken {
                            "taken"
                        } else {
                            "not taken as it is"
                        },
                        t.why
                            .as_ref()
                            .map_or(String::new(), |w| format!(" (its edges: {w})")),
                    ),
                    Err(e) => eprintln!(
                        "sldprt: {}: the regions it lists ({use_}) not read: {e}",
                        node.name
                    ),
                }
                // The contours it lists besides its regions (mitcad#5769).
                if contours_besides > 0 {
                    eprintln!(
                        "sldprt: {}: the {contours_besides} contours it lists besides its regions ({use_}): {}",
                        node.name,
                        match &contours_besides_loops {
                            Some(loops) => format!(
                                "{} regions, for the replay to check",
                                loops.as_array().map_or(0, Vec::len)
                            ),
                            None => "not read".to_owned(),
                        }
                    );
                }
            }
            // The one it took is taken.
            if shared.is_none() {
                match over {
                    Some(k) => {
                        unused.remove(k);
                    }
                    None => {
                        unused.pop();
                    }
                }
            }
            if let Some((j, ..)) = &shared {
                owned.push(*j);
            }
            let dims = dimensions(&nodes, dims_from, dims_to);
            let value_of = |name: &str| {
                dims.iter()
                    .find(|d| d.name == name)
                    .and_then(|d| archive::dimension_value(stream, d))
                    .filter(|v| *v > 0.0)
            };
            let depth = value_of("D1");
            // An end condition along a direction of its own first (its
            // direction lies where the others keep a zero), then as usual.
            let along = extents::along_direction(stream, end_from, end_to, end_tag);
            let mut end_at = match along {
                Some(a) => Some((a.kind, a.reversed, a.at)),
                None => end_condition(stream, end_from, end_to, end_tag),
            };
            // Blind and mid-plane need a depth: without one the object read
            // is a look-alike of the stream's end condition class; the end
            // condition that is neither (`end_condition_not_blind`).
            if depth.is_none()
                && along.is_none()
                && matches!(end_at, Some((BLIND | MID_PLANE, ..)))
                && let Some(other) = end_condition_not_blind(stream, end_from, end_to)
            {
                end_at = Some(other);
            }
            // Blind in a sheet metal part without a depth of its own: its
            // depth linked to the sheet's thickness, which its first side's
            // dimension record keeps (`linked_depth`, mitcad#5234).
            let linked = match (depth, end_at, sheet_thickness) {
                (None, Some((BLIND, _, at)), Some(t)) => linked_depth(stream, at, end_to, t),
                _ => None,
            };
            let depth = depth.or(linked);
            if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
                let second =
                    end_at.and_then(|(_, _, q)| end_condition(stream, q + 1, end_to, end_tag));
                eprintln!(
                    "sldprt: {}: end condition {end_at:?}, then {second:?}, dimensions {:?}",
                    node.name,
                    dims.iter()
                        .map(|d| (d.name.as_str(), archive::dimension_value(stream, d)))
                        .collect::<Vec<_>>()
                );
            }
            let end = end_at.map(|(kind, reversed, _)| (kind, reversed));
            // Its second side, where it goes both ways: the type and, blind,
            // the depth (`extents`, mitcad#2930, mitcad#6526).
            let second = end_at
                .and_then(|(kind, _, at)| Some((kind, extents::second_type(stream, at)?)))
                .map(|(kind, second)| (kind, second, value_of("D2")))
                .filter(|&(kind, second, depth)| extents::both_read(kind.into(), second, depth))
                .map(|(_, second, depth)| (second, depth));
            // Up to a surface or an offset from it: the face the first face
            // record after the end condition names, a point inside it and
            // its plane.
            let surface = end_at
                .filter(|(kind, ..)| matches!(*kind, UP_TO_SURFACE | OFFSET_FROM_SURFACE))
                .and_then(|(_, _, at)| target_face(stream, at, end_to, stored, &extruded));
            // Up to a vertex that is a sketch's point: that point of the
            // decoded sketch (`sketch_point_ref`); else a vertex of the
            // bodies, where the faces its record names meet on the stored
            // bodies (`faces::vertex_named`), which the replay finds by its
            // place.
            let vertex =
                end_at
                    .filter(|(kind, ..)| *kind == UP_TO_VERTEX)
                    .and_then(|(_, _, at)| {
                        let known: Vec<u32> = sketches_by_id.iter().map(|e| e.0).collect();
                        let sketch_point = sketch_point_ref(stream, at, end_to, &known).and_then(
                            |(feature, point)| {
                                let (_, t, _, s) =
                                    sketches_by_id.iter().rev().find(|e| e.0 == feature)?;
                                (point < s.points.len()).then(|| {
                                    json!({"kind": "sketch_entity", "objectType": "SketchPoint",
                                    "sketch_timeline_index": t, "id": format!("p{point}")})
                                })
                            },
                        );
                        sketch_point.or_else(|| {
                            let p = super::faces::vertex_named(stream, at, end_to, &stored.faces)
                                .or_else(|| {
                                    super::faces::vertex_named(
                                        stream,
                                        at,
                                        end_to,
                                        &stored.imported_faces,
                                    )
                                })
                                .or_else(|| super::faces::vertex_kept(stream, at, end_to))?;
                            Some(json!({"kind": "vertex", "objectType": "BRepVertex",
                            "point": [p[0] * CM, p[1] * CM, p[2] * CM]}))
                        })
                    });
            if std::env::var_os("MITCAD_IMPORT_TRACE").is_some()
                && let Some((kind, _, at)) = end_at
                && !matches!(kind, BLIND | MID_PLANE | THROUGH_ALL | THROUGH_ALL_BOTH)
            {
                eprintln!(
                    "sldprt: {}: end condition {kind}: records {:?}; bytes {}",
                    node.name,
                    super::faces::faces_named(stream, at, end_to),
                    stream
                        .get(at..(at + 160).min(end_to))
                        .map(|b| b.iter().map(|x| format!("{x:02x}")).collect::<String>())
                        .unwrap_or_default()
                );
            }
            // A cut whose sketch lies in the plane of a stored face goes
            // into the material, against that face's outward normal, as
            // only that side holds material there; out of a face it named
            // itself, where it started (`runs_against`).
            let into = used_profile
                .as_ref()
                .filter(|_| cut)
                .and_then(|(s, f)| runs_against(s, f, &stored.faces, node.id))
                // (Started off its sketch, or along a direction it names,
                // the faces in the sketch's plane tell nothing.)
                .filter(|_| value_of("D19").is_none() && along.is_none());
            let mut notes = Vec::new();
            // How far from its sketch it starts, along the sketch's normal
            // (`extents::starts_along_normal`).
            let start_offset = value_of("D19").map(|v| {
                extents::starts_along_normal(stream, end_to).map(|a| if a { v } else { -v })
            });
            // The direction it names, along the sketch's normal or not, and
            // the direction itself, on the normal's side, where it is not
            // square to the sketch (MitCad's extrusion along a direction).
            type OwnDirection = (bool, Option<[f64; 3]>);
            let own_direction: Option<Result<OwnDirection, &str>> = along.map(|a| {
                let v = a
                    .direction
                    .ok_or("the direction it runs along was not read")?;
                let (_, f) = used_profile
                    .as_ref()
                    .ok_or("the sketch it uses was not read")?;
                let c = dot3(v, f.axis(2));
                if c.abs() < 1e-6 {
                    return Err("the direction it runs along lies in its sketch");
                }
                let slanted = c.abs() < 1.0 - 1e-9;
                Ok((
                    c > 0.0,
                    slanted.then(|| if c > 0.0 { v } else { v.map(|x| -x) }),
                ))
            });
            let slanted = match own_direction {
                Some(Ok((_, d))) => d,
                _ => None,
            };
            // Whether its first side goes along the sketch's normal.
            let first_along = match (into, &used_profile, end) {
                (Some(o), Some((_, f)), _) => dot3(o, f.axis(2)) < 0.0,
                (_, _, end) => {
                    let reversed = end.is_some_and(|(_, r)| r);
                    match own_direction {
                        Some(Ok((positive, _))) => positive != reversed,
                        _ => reversed == cut,
                    }
                }
            };
            // Its drafts (`D3`, `D4`): the angle, and which way it leans by
            // its own walls on the stored bodies.
            let draft = |name: &str, first: bool| -> Result<Option<f64>, String> {
                let Some(a) = value_of(name) else {
                    return Ok(None);
                };
                if slanted.is_some() {
                    return Err(
                        "it has a draft along a direction that is not square to its sketch: not translated yet"
                            .to_owned(),
                    );
                }
                let (_, f) = used_profile
                    .as_ref()
                    .ok_or("the sketch it uses was not read")?;
                let n = f.axis(2);
                let off = start_offset.flatten().unwrap_or(0.0);
                let start: [f64; 3] = std::array::from_fn(|i| f.origin[i] + off * n[i]);
                let way = if first == first_along {
                    n
                } else {
                    n.map(|v| -v)
                };
                extents::leans_out(&stored.faces, node.id, way, start, a, cut)
                    .or_else(|| {
                        // No wall of its own left there: its dimension's points.
                        let (s, f) = used_profile.as_ref()?;
                        let node = dims.iter().find(|d| d.name == name)?;
                        let at = archive::measured_offset(stream, node)?;
                        let points = super::move_face::points::<3>(stream, at, stream.len())?;
                        extents::leans_by_its_dimension(&points, s, f, way)
                    })
                    .map(|out| Some(if out { a } else { -a }))
                    .ok_or_else(|| {
                        "which way its draft leans is not told by the stored bodies".to_owned()
                    })
            };
            let drafts = draft("D3", true).and_then(|a| {
                let b = if second.is_some() {
                    draft("D4", false)?
                } else {
                    None
                };
                Ok((a, b))
            });
            if linked.is_some() {
                notes.push("its depth is the sheet's thickness, which it is linked to".to_owned());
            }
            // What it keeps besides its sides, drafts and start: a thin
            // extrusion's walls are D5 and D6, its D7 the radius of
            // roundings it does not have (`super::thin`, `extents`); a
            // value of 0 is not used.
            if dims.iter().any(|d| {
                let read = match d.name.as_str() {
                    "D1" | "D3" | "D19" => true,
                    "D2" | "D4" => second.is_some(),
                    "D5" | "D6" | "D7" => thin,
                    _ => false,
                };
                !read && value_of(&d.name).is_some()
            }) {
                notes.push("a dimension of it is not read".to_owned());
            }
            // Both ways, its second side of a type not read.
            if second.is_none()
                && let Some((kind, _, at)) = end_at
                && !matches!(kind, MID_PLANE | THROUGH_ALL_BOTH)
                && extents::second_type(stream, at).is_some_and(|k| k != u32::from(BLIND))
            {
                notes.push("its second side is not read: only its first side is taken".to_owned());
            }
            // A thin extrusion's wall along its profile: the curves of its
            // sketch the contours it lists name (mitcad#6526: NIST's FTC 7,
            // two cuts along the lines of one sketch).
            let thin_curves: Option<Vec<usize>> = thin
                .then(|| {
                    let (from, to, id) = listed_span?;
                    let chosen = super::contours::chooser(stream, from, to, id)
                        // (Regions besides them have walls round them too:
                        // the whole sketch's.)
                        .filter(|c| c.regions.is_empty())?;
                    let (s, _) = used_profile.as_ref()?;
                    let ids: Vec<u32> = chosen.contours.into_iter().flatten().collect();
                    let curves: Vec<usize> = (0..s.curves.len())
                        .filter(|&k| {
                            s.construction.get(k) != Some(&true)
                                && s.segment_ids
                                    .get(k)
                                    .is_some_and(|own| own.iter().any(|i| ids.contains(i)))
                        })
                        .collect();
                    (!curves.is_empty()).then_some(curves)
                })
                .flatten();
            // An instance node (`Sketch3<3>`) after it: it uses a sketch an
            // earlier feature uses too, likely other contours of it *(the
            // private corpus: lab parts whose second cut of a shared sketch
            // cut nothing)*; where the regions it lists do not read
            // (`listed_regions`), it is given the whole sketch.
            if nodes[i + 1..next].iter().any(|n| instance_name(&n.name)) {
                let why = match &listed_regions {
                    Some(Err(why)) => Some(why.clone()),
                    Some(Ok(t)) => t.why.clone(),
                    None => None,
                };
                match why {
                    _ if listed_taken => {}
                    // (A thin wall runs along the curves it lists, closed or
                    // not.)
                    _ if thin_curves.is_some() => {}
                    Some(why) => notes.push(format!(
                        "it uses a sketch an earlier feature uses too: the regions it takes are not read ({why}), it is given the whole sketch"
                    )),
                    None => notes.push(
                        "it uses a sketch an earlier feature uses too: which of the sketch's contours it uses is not read, it is given the whole sketch"
                            .to_owned(),
                    ),
                }
            }
            // Where it starts: on its sketch's plane, as the import takes
            // it, or elsewhere, which is not read yet (`contours`).
            let on_sketch_plane =
                super::contours::starts_on_sketch_plane(stream, node.end, span_end, start_tag);
            if on_sketch_plane == Some(false) && start_offset.is_none() {
                notes.push(
                    "its start condition is not read: it starts on its sketch's plane".to_owned(),
                );
            }
            let distance = |v: f64| json!({"kind": "parameter", "value": v * CM, "unit": "cm"});
            let extent = match (end, depth) {
                (None, _) => Err("its end condition was not read"),
                (Some((BLIND, _)), Some(depth)) => Ok(json!({
                    "extentType": "OneSideFeatureExtentType",
                    "extentOne": {"_type": "DistanceExtentDefinition", "distance": distance(depth)}})),
                (Some((MID_PLANE, _)), Some(depth)) => Ok(json!({
                    "extentType": "SymmetricFeatureExtentType",
                    "symmetricExtent": {"_type": "SymmetricExtentDefinition",
                        "distance": distance(depth), "isFullLength": true}})),
                (Some((BLIND | MID_PLANE, _)), None) => Err("its depth was not read"),
                (Some((THROUGH_ALL, _)), _) => Ok(json!({
                "extentType": "OneSideFeatureExtentType",
                "extentOne": {"_type": "ThroughAllExtentDefinition",
                              "isPositiveDirection": first_along}})),
                (Some((UP_TO_SURFACE, _)), _) => match &surface {
                    Some(face) => Ok(json!({
                        "extentType": "OneSideFeatureExtentType",
                        "extentOne": {"_type": "ToEntityExtentDefinition", "entity": face}})),
                    None => Err(
                        "the face its end condition goes up to was not found on the stored bodies",
                    ),
                },
                // Short of the face by its depth: MitCad's offset lengthens
                // the extrusion when positive.
                (Some((OFFSET_FROM_SURFACE, _)), Some(depth)) => match &surface {
                    Some(face) => Ok(json!({
                        "extentType": "OneSideFeatureExtentType",
                        "extentOne": {"_type": "ToEntityExtentDefinition", "entity": face,
                                      "offset": distance(-depth)}})),
                    None => Err(
                        "the face its end condition goes up to was not found on the stored bodies",
                    ),
                },
                (Some((OFFSET_FROM_SURFACE, _)), None) => Err("its depth was not read"),
                (Some((THROUGH_ALL_BOTH, _)), _) => Ok(json!({
                    "extentType": "TwoSidesFeatureExtentType",
                    "hasTwoExtents": true,
                    "extentOne": {"_type": "ThroughAllExtentDefinition"},
                    "extentTwo": {"_type": "ThroughAllExtentDefinition"}})),
                (Some((UP_TO_NEXT, _)), _) => Ok(json!({
                "extentType": "OneSideFeatureExtentType",
                "extentOne": {"_type": "ToNextExtentDefinition",
                              "isPositiveDirection": first_along}})),
                (Some((UP_TO_VERTEX, _)), _) => match &vertex {
                    Some(point) => Ok(json!({
                        "extentType": "OneSideFeatureExtentType",
                        "extentOne": {"_type": "ToEntityExtentDefinition", "entity": point}})),
                    None => Err("the vertex its end condition goes up to was not read"),
                },
                (Some(_), _) => Err(
                    "its end condition (up to a face, a vertex or the next face) is not translated yet",
                ),
            };
            // Both ways: each side with its draft; one way, its first's.
            let extent = drafts.clone().and_then(|(d1, d2)| match (second, end) {
                (Some((kind, second_depth)), Some((first, _))) => extents::two_sides(
                    extents::Side {
                        kind: first.into(),
                        depth,
                        draft: d1,
                    },
                    extents::Side {
                        kind,
                        depth: second_depth,
                        draft: d2,
                    },
                    first_along,
                    surface.as_ref(),
                ),
                _ => extent.map_err(str::to_owned).map(|mut e| {
                    if let Some(a) = d1 {
                        e["taperAngleOne"] = extents::angle(a);
                    }
                    e
                }),
            });
            let extent = match own_direction {
                Some(Err(why)) => Err(why.to_owned()),
                _ => extent,
            };
            // Where it starts off its sketch.
            let extent = extent.and_then(|mut e| {
                if let Some(offset) = start_offset {
                    let offset = offset.ok_or("which way it starts off its sketch was not read")?;
                    e["startExtent"] =
                        json!({"_type": "OffsetStartDefinition", "offset": distance(offset)});
                }
                Ok(e)
            });
            let extent = extent.and_then(|mut e: Value| {
                if thin {
                    let t = value_of("D5").ok_or("its wall thickness was not read")?;
                    let (whole, frame) = used_profile
                        .as_ref()
                        .ok_or("the sketch it uses was not read")?;
                    // The curves it lists of its sketch; an open profile's
                    // are named (its sketch need not bound a region).
                    let kept = match &thin_curves {
                        Some(k) => super::thin::only(whole, k),
                        None => whole.clone(),
                    };
                    let s = &kept;
                    let drawn = |s: &Sketch| {
                        (0..s.curves.len())
                            .filter(|&k| s.construction.get(k) != Some(&true))
                            .count()
                    };
                    let part = drawn(s) < drawn(whole);
                    if part || !super::thin::closed(s) {
                        let entity = |k: usize| {
                            json!({"_type": "PathEntity", "entity": {"kind": "sketch_entity",
                                "sketch_timeline_index": used_sketch.as_ref().map(|u| u.0),
                                "id": format!("c{k}")}})
                        };
                        e["profile"] = Value::Array(
                            (0..s.curves.len())
                                .filter(|&k| s.construction.get(k) != Some(&true))
                                .map(entity)
                                .collect(),
                        );
                    }
                    let wall = super::thin::wall(
                        s,
                        frame,
                        t,
                        value_of("D6"),
                        &stored.cylinders,
                        &stored.planes,
                        slanted,
                        super::thin::Own {
                            faces: &stored.faces,
                            feature: node.id,
                            cut,
                        },
                    )?;
                    e["isThinExtrude"] = json!(true);
                    e["thinExtrudeWallLocationOne"] = json!(wall.location());
                    match wall {
                        super::thin::Wall::Both { outside, inside } => {
                            e["thinExtrudeWallThicknessOne"] = distance(outside);
                            e["_thinExtrudeWallThicknessInside"] = distance(inside);
                        }
                        _ => e["thinExtrudeWallThicknessOne"] = distance(t),
                    }
                }
                Ok(e)
            });
            let translated = match (&used_sketch, extent) {
                (Some((sketch_index, sketch_name, normal, _)), Ok(extent)) => {
                    let own = archive::u32_at(stream, node.end + 8);
                    // An addition that took no body made one of its own (its
                    // "merge result" off, or it touched none).
                    let apart = match body_lists.of(k) {
                        Some(lists) => lists.took.is_empty(),
                        None => own.is_some_and(|f| own_body(f, &added_ids, &stored.bodies)),
                    };
                    let operation = if cut {
                        "CutFeatureOperation"
                    } else if solid_made && !apart {
                        "JoinFeatureOperation"
                    } else {
                        "NewBodyFeatureOperation"
                    };
                    if !cut {
                        added_ids.extend(own);
                    }
                    solid_made = true;
                    // A cut goes into the material, against its sketch's
                    // normal (a face's outward one); adding material goes
                    // along it; the reverse flag turns either round.
                    let normal = slanted.unwrap_or(*normal);
                    let direction = match into {
                        Some(o) => o.map(|v| -v),
                        None if first_along => normal,
                        None => normal.map(|v| -v),
                    };
                    // Both ways, MitCad's first side goes along the normal
                    // whichever of the file's it is (`extents::two_sides`):
                    // the replay takes the first side's way from it.
                    let first_way = if second.is_some() { normal } else { direction };
                    let mut detail = json!({"operation": operation, "isSolid": true,
                        "profile": [{"kind": "profile", "sketch": sketch_name,
                                     "sketch_timeline_index": sketch_index}]});
                    body_of_its_own_apart(&mut detail);
                    if cut && let Some(scope) = scope_of(&placed, &timeline) {
                        detail["participantBodies"] = json!(scope);
                    }
                    for (k, v) in extent.as_object().into_iter().flatten() {
                        detail[k] = v.clone();
                    }
                    if let Some(d) = slanted {
                        detail["_direction"] = json!(d);
                    }
                    let along_curves = detail["profile"][0]["_type"] == "PathEntity";
                    // Its sketch's own area: the regions inside the
                    // sketch's curves, not one its curves bound with the
                    // edges of the face it lies on. Not when two of its
                    // curves run along one another: the replay counts
                    // them once where the sketch's contours count each,
                    // so the loop would select a hole the file leaves
                    // empty (`curves_run_along`); such a sketch keeps the
                    // replay's own region choice.
                    // A later use of a shared sketch (its instance node) is
                    // chosen by the stored bodies among all the sketch's
                    // regions, so its loop goes too where curves run along
                    // one another (a bar's tip block on its outline,
                    // mitcad#2930): the loop's own regions do not count.
                    let later_use = shared.is_some();
                    // A cut's own walls on the stored bodies: points in
                    // the space it emptied, beside each (mm), whose sketch
                    // regions are the cut's (`faces::wall_points`).
                    // (Square to the sketch: along another direction a wall
                    // lies over other regions the farther it goes.)
                    let walls = if cut && slanted.is_none() {
                        super::faces::wall_points(&stored.faces, node.id, direction)
                    } else {
                        Vec::new()
                    };
                    // So is a cut whose walls are on the stored bodies, its
                    // loop going where curves run along one another too (a
                    // bar tip's rebate cut, its sketch's outline drawn along
                    // a rectangle around it: the replay's own choice missed
                    // the rebate's corners).
                    let by_walls = !later_use
                        && !walls.is_empty()
                        && used_profile
                            .as_ref()
                            .is_some_and(|(s, _)| super::thin::curves_run_along(s));
                    // An addition that first uses a sketch later features
                    // use too: the sketch's whole loop is no more its own
                    // than a later use's (a sign's plate, its lettering's
                    // pockets cut by later uses: the loop took the letters'
                    // regions, not the plate's), so among all the regions
                    // too.
                    let first_of_shared =
                        !later_use && !cut && shared_sketches.contains(&sketch_name.as_str());
                    // An addition whose sketch's curves cross (a rectangle
                    // across a circle): the file extrudes the regions it
                    // selected among the overlapping contours, which the
                    // loop's even-odd ones need not be (a block extruded as
                    // the rectangle's part inside the circle), so among all
                    // the regions too (`thin::closed_curves_cross`).
                    let crossing = !cut
                        && used_profile
                            .as_ref()
                            .is_some_and(|(s, _)| super::thin::closed_curves_cross(s));
                    // An addition whose sketch draws a contour partly on
                    // another (curves along one another): no loop of whole
                    // curves is its selection, and the replay's own choice
                    // took the outline alone where the file also extrudes a
                    // region drawn on it (a hammer's 600 mm2 block, its
                    // body 48000 mm3 short): among all the regions, those
                    // the stored bodies fill (mitcad#2930).
                    let along = !cut
                        && used_profile
                            .as_ref()
                            .is_some_and(|(s, _)| super::thin::curves_run_along(s));
                    // The regions a later use of a shared sketch lists
                    // (mitcad#5199): its own choice, each region's outer
                    // loop and holes, no choice by the stored bodies
                    // (`_profile_listed`). What the file lists but is not
                    // taken (`listed_taken`) is kept for the corpus' counts
                    // (`_profile_listed_not_taken`, mitcad#5200).
                    if let Some(Ok(t)) = &listed_regions {
                        if listed_taken {
                            detail[t.key] = t.value.clone();
                            detail["_profile_listed"] = json!(t.kind);
                        } else {
                            detail["_profile_listed_not_taken"] = json!(t.kind);
                        }
                    }
                    // A cut's own walls on the stored bodies: points in the
                    // space it emptied, beside each (mm), whose sketch
                    // regions are the cut's (`faces::wall_points`). Also
                    // where it takes the regions it lists: they tell the
                    // cuts before it where it reached (mitcad#6490: a bar
                    // whose earlier cut left a piece of its end standing, as
                    // a later cut without walls may have emptied it).
                    if !walls.is_empty() {
                        detail["_cut_wall_points"] = json!(
                            walls
                                .iter()
                                .map(|p| p.map(|v| v * 1000.0))
                                .collect::<Vec<_>>()
                        );
                    }
                    if contours_besides > 0 {
                        detail["_profile_listed_contours_besides"] = json!(contours_besides);
                    }
                    // The regions the contours it lists besides its regions
                    // bound, for the replay to add where the stored bodies
                    // agree with them (mitcad#5769).
                    if listed_taken && let Some(loops) = &contours_besides_loops {
                        detail["_profile_listed_contours"] = loops.clone();
                    }
                    // A cut of bodies it names along an open profile: all
                    // on one side of it, closed beyond everything the part
                    // has (`open_cut`), as the outline of the face its
                    // sketch lies on may be another body's (mitcad#6526:
                    // NIST's FTC 7's pad, cut apart from the plate it stands
                    // on). The closing lines join the sketch, which no other
                    // feature uses.
                    let beyond = (cut
                        && !thin
                        && !later_use
                        && !listed_taken
                        && !along_curves
                        && slanted.is_none()
                        && detail["participantBodies"].is_array()
                        && !shared_sketches.contains(&sketch_name.as_str()))
                    .then_some(used_profile.as_ref())
                    .flatten()
                    .and_then(|(s, f)| {
                        let drawn = lines.iter().flat_map(|l| [l.start, l.end]);
                        let round = arcs.iter().flat_map(|a| {
                            [a.radius, -a.radius].map(|r| a.centre.map(|v| v + r))
                        });
                        let bodies = stored.bodies.iter().flat_map(|b| b.points.iter().copied());
                        let extent = drawn.chain(round).chain(bodies);
                        let closed =
                            super::open_cut::closed(s, f, &stored.faces, node.id, extent)?;
                        let item = timeline
                            .iter_mut()
                            .find(|it| it["index"] == json!(sketch_index))?;
                        if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
                            eprintln!(
                                "sldprt: {}: its open profile of {} lines closed by {} beyond the part",
                                node.name,
                                closed.profile.len() + s.curves.len() - closed.sketch.curves.len(),
                                closed.sketch.curves.len() - s.curves.len()
                            );
                        }
                        let with = sketch_detail(sketch_name, &closed.sketch, f);
                        for key in ["points", "curves"] {
                            item["detail"][key] = with[key].clone();
                            item["detail"]["counts"][key] = with["counts"][key].clone();
                        }
                        Some(profile_loops(&super::thin::only(
                            &closed.sketch,
                            &closed.profile,
                        )))
                    });
                    if beyond.is_none()
                        && !listed_taken
                        && (later_use || by_walls || first_of_shared || crossing || along)
                    {
                        detail["_profile_among_all"] = json!(true);
                    }
                    if let Some(loops) = beyond {
                        detail["_f3d_profile_loops"] = loops;
                    } else if let Some((s, _)) = &used_profile
                        && !listed_taken
                        && !along_curves
                        && (later_use
                            || by_walls
                            || crossing
                            || along
                            || !super::thin::curves_run_along(s))
                    {
                        // A cut's without the drawn curves that bound no
                        // area, which the even-odd rule would count; its
                        // regions are then still chosen by the stored
                        // bodies, as the loop is no longer every curve
                        // (mitcad#6526: NIST's CTC 2's Cut-Extrude8 took the
                        // whole end face besides its slot).
                        let loose = if cut {
                            super::thin::loose_curves(s)
                        } else {
                            Vec::new()
                        };
                        if loose.is_empty() {
                            detail["_f3d_profile_loops"] = profile_loops(s);
                        } else {
                            let kept: Vec<usize> =
                                (0..s.curves.len()).filter(|k| !loose.contains(k)).collect();
                            detail["_f3d_profile_loops"] =
                                profile_loops(&super::thin::only(s, &kept));
                            detail["_profile_among_all"] = json!(true);
                        }
                        // The loop's even-odd regions need not be the
                        // file's (a curve ending inside another, a sketch
                        // another feature uses too, a curve with an open
                        // end, a square whose corners cross a rim circle,
                        // a bar's outline split along its middle): where
                        // they are no exact selection the replay keeps
                        // those the stored bodies fill, or a cut emptied.
                        detail["_profile_by_stored_bodies"] = json!(true);
                        // An addition keeps the loop's two or more regions
                        // but where its curves tell (a region a later cut
                        // takes through shows no material in the stored
                        // bodies).
                        if super::thin::curve_ends_inside_another(s)
                            || shared_sketches.contains(&sketch_name.as_str())
                        {
                            detail["_profile_join_by_stored_bodies"] = json!(true);
                        }
                        // What the file lists but is not taken as it is (a
                        // first use's regions or contours, a later use's
                        // contours, regions read by a point inside each or
                        // by their boxes): the replay takes it where the
                        // stored bodies agree with it, region by region,
                        // before choosing by the stored bodies
                        // (`_profile_listed_check`, mitcad#5499).
                        if let Some(Ok(t)) = &listed_regions {
                            detail["_profile_listed_check"] =
                                json!({"kind": t.kind, "value": t.value});
                            if let Some((t, how)) = &last_list {
                                let key = match how {
                                    super::contours::Last::Fuller => "_profile_listed_fuller",
                                    super::contours::Last::Other => "_profile_listed_last",
                                };
                                detail[key] = json!({"kind": t.kind, "value": t.value});
                            }
                        }
                    }
                    let mut item = json!({"index": index, "name": node.name,
                        "objectType": "ExtrudeFeature", "detail": detail,
                        "_f3d": {"extrude": {"direction_vector": first_way}}});
                    // Its start read as on its sketch's plane: the stream
                    // decoder's start 0 (`ExtrudeF3d::start`).
                    if on_sketch_plane == Some(true) {
                        item["_f3d"]["extrude"]["start"] = json!(0);
                    }
                    // A later cut of a shared sketch that names no face of
                    // the stored bodies, whose faces name their features:
                    // it changed nothing there, and comes in suppressed with
                    // its definition *(the private corpus: the bars' second
                    // cut of their tip sketch, whose regions the stored
                    // bodies keep all their material in; cutting the
                    // sketch's whole area split the tip into pieces)*.
                    let named = |f: &super::faces::StoredFace| {
                        f.ids.iter().any(|n| n.get(1) == Some(&i64::from(node.id)))
                    };
                    if cut
                        && later_use
                        && !stored.moved_bodies
                        && stored.faces.iter().any(|f| !f.ids.is_empty())
                        && !stored.faces.iter().any(named)
                    {
                        item["isSuppressed"] = json!(true);
                        notes.push(UNCHANGED.to_owned());
                    }
                    timeline.push(item);
                    last_modelling = Some(index);
                    true
                }
                (None, _) => {
                    notes.push("the sketch it uses was not read".to_owned());
                    false
                }
                (_, Err(e)) => {
                    notes.push(e);
                    false
                }
            };
            // One way by a depth: its faces are known by its sketch.
            if translated
                && !thin
                && slanted.is_none()
                && second.is_none()
                && let (Some((BLIND, _)), Some(depth), Some((s, frame))) =
                    (end, depth, &used_profile)
                && let Ok((draft, _)) = &drafts
            {
                let n = frame.axis(2);
                let (direction, sign) = if first_along {
                    (n, 1.0)
                } else {
                    (n.map(|v| -v), -1.0)
                };
                let taken = match &listed_regions {
                    Some(Ok(t)) => Some(Some(t)),
                    Some(Err(_)) => None,
                    None => Some(None),
                };
                extruded.push(super::made_faces::Extruded {
                    feature: node.id,
                    sketch: s.clone(),
                    frame: *frame,
                    direction,
                    start: sign * start_offset.flatten().unwrap_or(0.0),
                    depth,
                    draft: draft.unwrap_or(0.0),
                    outlines: taken.map_or_else(Vec::new, |t| super::contours::outlines(s, t)),
                });
            }
            remember(
                &mut made,
                node,
                translated.then_some((index, "ExtrudeFeature")),
            );
            placed.push((k, last_modelling.filter(|_| translated)));
            features.push(Feature {
                name: node.name.clone(),
                kind: if thin {
                    Kind::Other("thin extrusion")
                } else {
                    Kind::Extrude
                },
                translated,
                notes,
            });
            continue;
        }
        if is_revolve {
            let dims = dimensions(&nodes, i, next);
            let in_range = |v: &f64| *v > 0.0 && *v <= std::f64::consts::TAU + 1e-9;
            // Its angle, else (the cosmetic threads of its faces right
            // after it, their dimensions before its own) the first angle
            // parameter after those threads' nodes *(the owner's assemblies
            // of 7.12.2026: an axle's revolution, its full turn after two
            // threads' lengths; mitcad#2930)*.
            let angle = dims
                .iter()
                .find(|d| d.name == "D1")
                .and_then(|d| archive::dimension_value(stream, d))
                .filter(in_range)
                .or_else(|| {
                    let thread = |n: &Node| {
                        matches!(
                            n.class.as_deref(),
                            Some("moCosmeticThread_c" | "moDerivedCosmeticThread_c")
                        )
                    };
                    let mut j = k + 1;
                    while items.get(j).is_some_and(|&n| thread(&nodes[n])) {
                        j += 1;
                    }
                    if j == k + 1 {
                        return None;
                    }
                    let to = items.get(j).copied().unwrap_or(nodes.len());
                    dimensions(&nodes, i, to)
                        .into_iter()
                        .find(|d| {
                            d.name == "D1" && d.class.as_deref() == Some("moAngleParameter_c")
                        })
                        .and_then(|d| archive::dimension_value(stream, d))
                        .filter(in_range)
                });
            let mut notes = Vec::new();
            // A revolution takes the last sketch read.
            unused.clear();
            let translated = match (&last_sketch, angle) {
                (Some((sketch_index, sketch_name, _, line_ids)), Some(angle)) => {
                    let own = archive::u32_at(stream, node.end + 8);
                    // An addition that took no body made one of its own (its
                    // "merge result" off, or it touched none).
                    let apart = match body_lists.of(k) {
                        Some(lists) => lists.took.is_empty(),
                        None => own.is_some_and(|f| own_body(f, &added_ids, &stored.bodies)),
                    };
                    let operation = if class == "moRevCut_c" {
                        "CutFeatureOperation"
                    } else if solid_made && !apart {
                        "JoinFeatureOperation"
                    } else {
                        "NewBodyFeatureOperation"
                    };
                    if class != "moRevCut_c" {
                        added_ids.extend(own);
                    }
                    solid_made = true;
                    let mut detail = json!({"operation": operation, "isSolid": true,
                        "extentDefinition": {"_type": "AngleExtentDefinition",
                            "angle": {"kind": "parameter", "value": angle, "unit": "rad"}},
                        "profile": [{"kind": "profile", "sketch": sketch_name,
                                     "sketch_timeline_index": sketch_index}],
                        // Which of the sketch's regions it turns is not
                        // read: those the stored bodies fill (a ring drawn
                        // as a rectangle on the outline's edge, mitcad#2930).
                        "_profile_by_stored_bodies": true});
                    // Points in its material beside its own stored walls
                    // (mm): where a later item adds material, they tell its
                    // regions (mitcad#7117).
                    let own_walls = super::faces::inner_wall_points(&stored.faces, node.id);
                    if class != "moRevCut_c" && !own_walls.is_empty() {
                        detail["_own_wall_points"] = json!(
                            own_walls
                                .iter()
                                .map(|p| p.map(|v| v * 1000.0))
                                .collect::<Vec<_>>()
                        );
                    }
                    body_of_its_own_apart(&mut detail);
                    if class == "moRevCut_c"
                        && let Some(scope) = scope_of(&placed, &timeline)
                    {
                        detail["participantBodies"] = json!(scope);
                    }
                    // One direction or mid-plane; other types left open.
                    // The file's mid-plane angle is the whole turn, split
                    // evenly; the dump's symmetric angle is each side's.
                    match revolve_type(stream, node.end, span_end) {
                        Some(0) => {
                            detail["extentDefinition"]["isSymmetric"] = json!(false);
                            // A turn short of a full one: its sense from
                            // its start face on the stored bodies, the
                            // dump's positive angle turning the profile
                            // towards the sketch's normal (mitcad#5444).
                            let against = (class != "moRevCut_c"
                                && angle < std::f64::consts::TAU - 1e-9)
                                .then_some(last_profile.as_ref())
                                .flatten()
                                .and_then(|(_, frame)| {
                                    revolve_against_normal(frame, &stored.faces, node.id)
                                });
                            if against == Some(true) {
                                detail["extentDefinition"]["angle"]["value"] = json!(-angle);
                            }
                        }
                        Some(6) => {
                            detail["extentDefinition"]["isSymmetric"] = json!(true);
                            detail["extentDefinition"]["angle"]["value"] = json!(angle / 2.0);
                        }
                        _ => {}
                    }
                    let axis = axis_line(stream, node.end, span_end, line_ids).or_else(|| {
                        let (s, frame) = last_profile.as_ref()?;
                        axis_by_stored_faces(s, frame, &stored.faces, node.id)
                    });
                    match axis {
                        Some(curve) => {
                            detail["axis"] = json!({"kind": "sketch_entity",
                                "objectType": "SketchLine",
                                "sketch_timeline_index": sketch_index,
                                "id": format!("c{curve}")});
                            // The file closes a profile left open towards
                            // its centre-line axis along the axis: the axis
                            // is drawn geometry of the sketch. A plane's
                            // or axis's projected line stays construction
                            // geometry (mitcad#5448).
                            if let Some(c) = usize::try_from(*sketch_index)
                                .ok()
                                .and_then(|s| timeline.get_mut(s))
                                .and_then(|s| s["detail"]["curves"].get_mut(curve))
                                .and_then(Value::as_object_mut)
                                .filter(|c| c.get("isReference") != Some(&json!(true)))
                            {
                                c.remove("isConstruction");
                            }
                        }
                        None => notes.push(
                            "its axis is not read: it is looked for among its sketch's lines and the origin axes"
                                .to_owned(),
                        ),
                    }
                    timeline.push(json!({"index": index, "name": node.name,
                        "objectType": "RevolveFeature", "detail": detail}));
                    last_modelling = Some(index);
                    true
                }
                (None, _) => {
                    notes.push("the sketch it uses was not read".to_owned());
                    false
                }
                (_, None) => {
                    notes.push("its angle was not read".to_owned());
                    false
                }
            };
            remember(
                &mut made,
                node,
                translated.then_some((index, "RevolveFeature")),
            );
            placed.push((k, last_modelling.filter(|_| translated)));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Revolve,
                translated,
                notes,
            });
            continue;
        }
        // A fillet whose radius runs along its edges (mitcad#6526).
        if class == "VarFillet_c" {
            let radii: Option<Vec<f64>> = dimensions(&nodes, i, next)
                .iter()
                .enumerate()
                .map(|(n, d)| {
                    // `D0`, then `D01`, `D02`, … in their order.
                    let name = if n == 0 {
                        "D0".to_owned()
                    } else {
                        format!("D0{n}")
                    };
                    (d.name == name).then_some(())?;
                    archive::dimension_value(stream, d)
                })
                .collect();
            let order: Vec<u32> = items.iter().map(|&n| nodes[n].id).collect();
            let sets = radii
                .ok_or_else(|| "its radii were not read".to_owned())
                .and_then(|r| variable_sets(&r, node.id, &order, stored))
                .and_then(|s| {
                    if solid_made {
                        Ok(s)
                    } else {
                        Err("there is no body to round".to_owned())
                    }
                });
            let done = match sets {
                Ok(sets) => {
                    timeline.push(json!({"index": index, "name": node.name,
                        "objectType": "FilletFeature",
                        "detail": {"edgeSets": sets, "isTangentChain": false}}));
                    last_modelling = Some(index);
                    Ok((index, "FilletFeature"))
                }
                Err(e) => Err(e),
            };
            remember(&mut made, node, done.as_ref().ok().copied());
            placed.push((k, last_modelling.filter(|_| done.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("fillet"),
                translated: done.is_ok(),
                notes: done.err().into_iter().collect(),
            });
            continue;
        }
        if matches!(class, "Fillet_c" | "Chamfer_c") {
            let fillet = class == "Fillet_c";
            let size_of = |n: usize, to: usize| {
                dimensions(&nodes, n, to)
                    .iter()
                    .find(|d| d.name == "D1")
                    .and_then(|d| archive::dimension_value(stream, d))
            };
            // Every blend of this kind's size, to tell them apart.
            let sizes: Vec<f64> = items
                .iter()
                .enumerate()
                .filter(|&(_, &n)| nodes[n].class.as_deref() == Some(class))
                .filter_map(|(m, &n)| size_of(n, items.get(m + 1).copied().unwrap_or(nodes.len())))
                .collect();
            let dims = dimensions(&nodes, i, next);
            // The second size: D2 (an angle), or D3 (a chamfer's second
            // distance, mitcad#2930).
            let second = ["D2", "D3"]
                .iter()
                .find_map(|name| dims.iter().find(|d| d.name == *name))
                .and_then(|d| {
                    let v = archive::dimension_value(stream, d)?;
                    // An angle: an angle parameter, or a value no chamfer's
                    // distance has (radians up to a right angle).
                    let angle = d.class.as_deref().is_some_and(|c| c.contains("Angle"))
                        || (0.1..std::f64::consts::FRAC_PI_2).contains(&v);
                    Some((v, angle))
                });
            let size = size_of(i, next).filter(|v| *v > 0.0);
            // The stored fillets, those whose side a later fillet took away
            // whole by the sketches read so far where one of their lines
            // gives it ([`super::edges::Lost`]).
            let resolved: Vec<_> = stored
                .lost
                .iter()
                .filter_map(|l| Some((l, l.edges(&lines)?)))
                .collect();
            let rolled: Vec<super::edges::BlendEdge> = stored
                .rolled_over
                .iter()
                .filter_map(|r| r.edge(&lines))
                .collect();
            let fillets: Vec<super::edges::BlendEdge> = stored
                .fillets
                .iter()
                .filter(|e| !resolved.iter().any(|(l, _)| l.stored().any(|s| s == *e)))
                .map(|e| {
                    stored
                        .swallowed
                        .iter()
                        .filter(|w| w.stored() == e)
                        .find_map(|w| w.edge(&lines))
                        .unwrap_or(*e)
                })
                .chain(resolved.iter().flat_map(|(_, edges)| edges.iter().copied()))
                .chain(rolled.iter().copied())
                .collect();
            // Its own stored fillet faces all of its first radius: one
            // radius whatever other values it keeps *(the private corpus:
            // bar tips' corner fillet of 1.5 mm with a second value, its six
            // faces all of 1.5 mm; mitcad#2930)*.
            let one_radius = |r: f64| {
                let own = archive::u32_at(stream, node.end + 8).filter(|&f| f != u32::MAX);
                own.is_some_and(|f| {
                    let mine: Vec<_> = fillets.iter().filter(|e| e.named_by(f)).collect();
                    !mine.is_empty() && mine.iter().all(|e| (e.size - r).abs() < 1e-9)
                })
            };
            let blend = match (size, second) {
                (None, _) => Err("its size was not read".to_owned()),
                (Some(r), Some(_))
                    if fillet && dims.iter().any(|d| d.name != "D1") && !one_radius(r) =>
                {
                    Err("a fillet of more than one radius is not translated yet".to_owned())
                }
                (Some(r), _) if fillet => Ok(Blend::Fillet(r)),
                // At 45° too: on faces not square to each other (a plane
                // and a pipe thread's taper) the angle, not a second equal
                // distance, is the file's chamfer.
                (Some(d), Some((a, true))) => Ok(Blend::Angle(d, a)),
                (Some(d), Some((d2, false))) if (d2 - d).abs() > 1e-9 && d2 > 0.0 => {
                    Ok(Blend::Two(d, d2))
                }
                (Some(d), _) => Ok(Blend::Equal(d)),
            };
            // No face of the stored bodies, whose faces name their
            // features, names it: it left nothing in them (it failed in the
            // file, or later features took all it made away).
            let unchanged = solid_made
                && !stored.moved_bodies
                && stored.faces.iter().any(|f| !f.ids.is_empty())
                && !stored
                    .faces
                    .iter()
                    .any(|f| f.ids.iter().any(|n| n.get(1) == Some(&i64::from(node.id))));
            let result = blend.clone().and_then(|blend| {
                blend_edges_of(
                    blend,
                    &sizes,
                    archive::u32_at(stream, node.end + 8).filter(|&f| f != u32::MAX),
                    if fillet { &fillets } else { &stored.chamfers },
                    &arcs,
                    &lines,
                    &stored.face_kinds,
                )
                .map(|edges| (blend, edges))
            });
            // One that changed nothing names its edges by the faces they
            // lie between, which the stored bodies keep: it comes in
            // suppressed with its definition (one size: which face a
            // second distance lies on is not known there).
            let one_size = |b: &Blend| match *b {
                Blend::Fillet(_) | Blend::Equal(_) => true,
                Blend::Angle(_, a) => (a - std::f64::consts::FRAC_PI_4).abs() <= 1e-9,
                Blend::Two(..) => false,
            };
            let failed = match (&result, &blend) {
                (Err(_), Ok(b)) if unchanged && one_size(b) => {
                    archive::u32_at(stream, node.end + 8)
                        .and_then(|own| {
                            failed_blend_edges(stream, node.end, span_end, own, b.size(), stored)
                        })
                        .map(|edges| (*b, edges))
                }
                _ => None,
            };
            if std::env::var_os("MITCAD_IMPORT_TRACE").is_some() && unchanged {
                eprintln!(
                    "sldprt: {}: changed nothing in the stored bodies; its edges by their faces: {:?}",
                    node.name,
                    failed.as_ref().map(|(_, e)| e.len())
                );
            }
            let result = match (result, failed) {
                (Err(_), Some(found)) => Ok(found),
                (result, _) => result,
            };
            let failed_in_file = unchanged && result.is_ok();
            if result.is_err() && std::env::var_os("MITCAD_IMPORT_TRACE").is_some() {
                let found = if fillet { &fillets } else { &stored.chamfers };
                eprintln!(
                    "sldprt: {}: feature {:?}, size {size:?}, second {second:?}; stored blends (size, size2, features): {:?}; faces of the feature by kind: {:?}",
                    node.name,
                    archive::u32_at(stream, node.end + 8),
                    found
                        .iter()
                        .map(|e| (e.size, e.size2, e.features))
                        .collect::<Vec<_>>(),
                    stored
                        .face_kinds
                        .iter()
                        .filter(|(f, _)| Some(*f) == archive::u32_at(stream, node.end + 8))
                        .collect::<Vec<_>>(),
                );
            }
            let translated = match result {
                Ok((blend, edges)) if solid_made => {
                    let length =
                        |v: f64| json!({"kind": "parameter", "value": v * CM, "unit": "cm"});
                    let set = match blend {
                        Blend::Fillet(r) => json!({"_type": "ConstantRadiusFilletEdgeSet",
                            "radius": length(r), "edges": edges}),
                        Blend::Equal(d) => json!({"_type": "EqualDistanceChamferEdgeSet",
                            "distance": length(d), "edges": edges}),
                        Blend::Two(d1, d2) => json!({"_type": "TwoDistancesChamferEdgeSet",
                            "distanceOne": length(d1), "distanceTwo": length(d2),
                            "edges": edges}),
                        Blend::Angle(d, a) => {
                            let mut set = json!({"_type": "DistanceAndAngleChamferEdgeSet",
                                "distance": length(d),
                                "angle": {"kind": "parameter", "value": a, "unit": "rad"},
                                "edges": edges});
                            let feature =
                                archive::u32_at(stream, node.end + 8).filter(|&f| f != u32::MAX);
                            if let Some(second) =
                                distance_on_second(blend, feature, &stored.chamfers)
                            {
                                set["isFlipped"] = json!(second);
                            }
                            set
                        }
                    };
                    let kind = if fillet {
                        "FilletFeature"
                    } else {
                        "ChamferFeature"
                    };
                    let mut item = json!({"index": index, "name": node.name,
                        "objectType": kind, "detail": {"edgeSets": [set]}});
                    // One that changed nothing comes in suppressed with
                    // its definition, as it failed in the file
                    // (mitcad#2929).
                    if failed_in_file {
                        item["isSuppressed"] = json!(true);
                        item["healthState"] = json!(FAILED_IN_FILE);
                        unchanged_ids.push(node.id);
                    }
                    timeline.push(item);
                    last_modelling = Some(index);
                    Ok((index, kind))
                }
                Ok(_) => Err("there is no body to round".to_owned()),
                // One that changed nothing whose edges were not found comes
                // in suppressed without its definition *(the private corpus:
                // processor bars' second fillet, bar tips' first;
                // mitcad#2930)*.
                Err(e) if unchanged => {
                    unchanged_ids.push(node.id);
                    unchanged_names.push(node.name.clone());
                    suppressed_names.push(node.name.clone());
                    Err(format!("{UNCHANGED} ({e})"))
                }
                Err(e) => Err(e),
            };
            remember(&mut made, node, translated.as_ref().ok().copied());
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other(if fillet { "fillet" } else { "chamfer" }),
                translated: translated.is_ok(),
                notes: match translated {
                    Ok(_) if failed_in_file => vec![UNCHANGED.to_owned()],
                    Ok(_) => faces_without_edges_note(
                        node.id,
                        &still_edgeless(&stored.edgeless, &rolled),
                    )
                    .into_iter()
                    .collect(),
                    Err(e) => vec![e],
                },
            });
            continue;
        }
        // An imported body (`moBaseBody_c`): the bodies the part's imported
        // feature keeps (`Config-<id>-FeatureBodies`), the history's first
        // body, as the file's own base feature. The base feature keeps
        // every imported feature's bodies (`Part::imported_bodies`): a later
        // imported body with nothing modelled since the first is in it.
        if class == "moBaseBody_c" {
            let translated = if let Some(base) = base_item {
                if last_modelling == Some(base) {
                    Ok(())
                } else {
                    Err("a second imported body is not translated yet".to_owned())
                }
            } else if solid_made {
                Err("an imported body after other bodies is not translated yet".to_owned())
            } else {
                timeline.push(json!({"index": index, "name": node.name,
                    "objectType": "BaseFeature", "detail": {}}));
                last_modelling = Some(index);
                base_item = Some(index);
                added_ids.extend(archive::u32_at(stream, node.end + 8));
                solid_made = true;
                Ok(())
            };
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("imported body"),
                translated: translated.is_ok(),
                notes: translated.err().into_iter().collect(),
            });
            continue;
        }
        // A mirror of bodies (`moMirrorSolid_c`): the body the history made
        // first (every later feature joined it), about the plane its
        // geometry block gives. A plane given as a face of the body keeps
        // no geometry there; where that body is the imported one, the face
        // is one of the imported body's whose image about it the stored
        // bodies hold (`mirror::mirror_faces`, the next one for each such
        // mirror), referred to as a face, which the replay finds by its
        // plane.
        // A combine of bodies: the bodies the history made so far, where its
        // list of bodies holds as many (`combine_detail`).
        if class == "moCombineBodies_c" {
            let made_so_far = |timeline: &[Value]| -> Vec<i64> {
                timeline
                    .iter()
                    .filter(|t| {
                        t["objectType"] == "BaseFeature"
                            || (t["detail"]["operation"] == "NewBodyFeatureOperation"
                                // (A surface is no body to combine, mitcad#6547.)
                                && t["detail"]["isSolid"] != false)
                    })
                    .filter_map(|t| t["index"].as_i64())
                    .collect()
            };
            // A join of more bodies than the history made: the additions it
            // unites joined the first body already (their lists of bodies
            // not read, a boss beside an imported body is translated as
            // joining it), so the history holds the combine's
            // result and it adds nothing *(the private corpus: two rudders
            // whose boss beside an imported body is combined with it)*.
            // Not where its own lists tell each of its bodies, all of them
            // bodies of the timeline: a join of those, the earliest the
            // target (`bodies::Bodies::taken`).
            let maker = |id: u32| made.get(&id).and_then(|m| m.as_ref()).map(|m| m.index);
            let new_bodies = made_so_far(&timeline);
            let lists = combine_lists(stream, node.end, span_end);
            let told = lists
                .filter(|&(op, _)| op == Some(2))
                .and_then(|_| {
                    let mut began = body_lists.taken(k)?;
                    began.sort_unstable();
                    bodies_began(&began, &placed, &timeline)
                })
                .filter(|told| told.len() > 1);
            let joined_already = told.is_none()
                && lists.is_some_and(|(op, n)| op == Some(2) && n > new_bodies.len())
                && timeline.iter().any(|t| {
                    t["objectType"] == "ExtrudeFeature"
                        && t["detail"]["operation"] == "JoinFeatureOperation"
                });
            if joined_already {
                placed.push((k, None));
                features.push(Feature {
                    name: node.name.clone(),
                    kind: Kind::Other("body operation"),
                    translated: true,
                    notes: vec![
                        "the bodies it joins are one already: the extrusions it unites joined them"
                            .to_owned(),
                    ],
                });
                continue;
            }
            let translated = match told {
                Some(told) => Ok(json!({
                    "targetBody": told[0],
                    "toolBodies": told[1..],
                    "operation": "JoinFeatureOperation",
                    "isKeepToolBodies": false,
                })),
                None => combine_detail(stream, node.end, span_end, &new_bodies, &maker),
            }
            .map(|detail| {
                timeline.push(json!({"index": index, "name": node.name,
                    "objectType": "CombineFeature", "detail": detail}));
                last_modelling = Some(index);
            });
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("body operation"),
                translated: translated.is_ok(),
                notes: translated.err().into_iter().collect(),
            });
            continue;
        }
        // A knit of surfaces (`moSewRefSurface_c`): the bodies the history
        // made so far sewn together, a solid where their faces close up
        // (the model's `stitch`), within the import's geometric tolerance
        // (0.01 mm, mitcad#224); which surfaces it takes is not read *(the
        // private corpus: a hopper's two imported surface bodies knitted,
        // then filled)*.
        // A split of the bodies by a sketch's curves (`moSplit_c` whose
        // curve reference names a decoded sketch, `sketch_curve_ref`): the
        // bodies the history made so far, cut by the sketch's drawn curves
        // (extended, as a split's sketch is); which pieces the file keeps is
        // not read, all stay. A split by a surface's faces is not
        // translated yet.
        if class == "moSplit_c" {
            let known: Vec<u32> = sketches_by_id.iter().map(|e| e.0).collect();
            let tool = sketch_curve_ref(stream, node.end, span_end, &known)
                .and_then(|f| sketches_by_id.iter().rev().find(|e| e.0 == f));
            let bodies: Vec<i64> = timeline
                .iter()
                .filter(|t| {
                    t["objectType"] == "BaseFeature"
                        || t["detail"]["operation"] == "NewBodyFeatureOperation"
                })
                .filter_map(|t| t["index"].as_i64())
                .collect();
            let translated = match tool {
                None => Err(
                    "its tool is not a sketch's curves: a split by faces is not translated yet"
                        .to_owned(),
                ),
                Some(_) if bodies.is_empty() => Err("there is no body to split".to_owned()),
                Some((_, t, _, sk)) => {
                    let curves: Vec<Value> = (0..sk.curves.len())
                        .filter(|&k| sk.construction.get(k) != Some(&true))
                        .map(|k| {
                            json!({"kind": "sketch_entity", "objectType": "SketchCurve",
                            "sketch_timeline_index": t, "id": format!("c{k}")})
                        })
                        .collect();
                    if curves.is_empty() {
                        Err("its sketch has no drawn curves".to_owned())
                    } else {
                        let body = |producer: i64| json!({"kind": "body", "objectType": "BRepBody", "_f3d": {"producer": producer}});
                        timeline.push(json!({"index": index, "name": node.name,
                            "objectType": "SplitBodyFeature",
                            "detail": {"splitBodies": bodies.iter().map(|&b| body(b)).collect::<Vec<_>>(),
                                "splittingTools": curves, "isSplittingToolExtended": true}}));
                        last_modelling = Some(index);
                        Ok(())
                    }
                }
            };
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("split"),
                translated: translated.is_ok(),
                notes: translated.err().into_iter().collect(),
            });
            continue;
        }
        if class == "moSewRefSurface_c" {
            // (The base feature's bodies each by its index among them: the
            // imported features' bodies, `StoredFaces::imported_bodies`.)
            let made: Vec<(i64, usize)> = timeline
                .iter()
                .flat_map(|t| {
                    let count = if t["objectType"] == "BaseFeature" {
                        stored.imported_bodies.len().max(1)
                    } else if t["detail"]["operation"] == "NewBodyFeatureOperation" {
                        1
                    } else {
                        0
                    };
                    let item = t["index"].as_i64();
                    (0..count).filter_map(move |k| Some((item?, k)))
                })
                .collect();
            let translated = if made.len() < 2 {
                Err("there are not two bodies to knit".to_owned())
            } else {
                let body = |(producer, k): (i64, usize)| json!({"kind": "body", "objectType": "BRepBody", "_f3d": {"producer": producer, "body_index": k}});
                timeline.push(json!({"index": index, "name": node.name,
                    "objectType": "StitchFeature",
                    "detail": {"stitchSurfaces": made.iter().map(|&b| body(b)).collect::<Vec<_>>(),
                        "tolerance": 0.001}}));
                last_modelling = Some(index);
                Ok(())
            };
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("surface knit"),
                translated: translated.is_ok(),
                notes: translated.err().into_iter().collect(),
            });
            continue;
        }
        // A surface offset (`moOffsetRefSurface_c`): a new surface body of
        // the faces its records name, moved by its distance (`D1`; 0 copies
        // them), `super::dressup::surface_offset`.
        if class == "moOffsetRefSurface_c" {
            let dims = dimensions(&nodes, i, next);
            let distance = dims
                .iter()
                .find(|d| d.name == "D1")
                .and_then(|d| archive::dimension_value(stream, d));
            let later: Vec<u32> = nodes[i + 1..]
                .iter()
                .filter_map(|n| archive::u32_at(stream, n.end + 8))
                .collect();
            let records_end = dims.first().map_or(span_end, |d| d.start);
            let translated = distance
                .ok_or_else(|| "its distance was not read".to_owned())
                .and_then(|d| {
                    super::dressup::surface_offset(
                        stream,
                        (node.end, records_end),
                        d,
                        &stored.faces,
                        &later,
                        &|f| stored.face_reference(f),
                    )
                })
                .map(|detail| {
                    timeline.push(json!({"index": index, "name": node.name,
                        "objectType": "SurfaceOffsetFeature", "detail": detail}));
                    last_modelling = Some(index);
                });
            // (Its body is named by it: a surface cut's, mitcad#6547.)
            remember(
                &mut made,
                node,
                translated
                    .is_ok()
                    .then_some((index, "SurfaceOffsetFeature")),
            );
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("surface offset"),
                translated: translated.is_ok(),
                notes: translated.err().into_iter().collect(),
            });
            continue;
        }
        // Surface cuts, scales, trimmed and extended surfaces: the bodies
        // their records name (`super::surface_ops`, mitcad#6547).
        if matches!(
            class,
            "moSurfCut_c" | "moScale_c" | "moTrimRefSurface_c" | "moExtendRefSurface_c"
        ) {
            let dims: Vec<Option<f64>> = dimensions(&nodes, i, next)
                .iter()
                .map(|d| archive::dimension_value(stream, d))
                .collect();
            let centre = scale_centres.iter().find(|(at, _)| *at == k).map(|c| c.1);
            let maker = |id: u32| {
                let m = made.get(&id)?.as_ref()?;
                Some(match m.object_type {
                    "SurfaceTrimFeature" | "SurfaceExtendFeature" => {
                        super::surface_ops::Maker::Kept
                    }
                    _ => super::surface_ops::Maker::Item(m.index),
                })
            };
            let record = (node.end, span_end);
            let translated = match class {
                "moSurfCut_c" if !solid_made => Err("there is no body to cut".to_owned()),
                "moSurfCut_c" => surface_cut_detail(stream, record, node.id, stored, &maker)
                    .map(|d| ("SurfaceCutFeature", d)),
                "moScale_c" => {
                    scale_detail(stream, record, centre, &maker).map(|d| ("ScaleFeature", d))
                }
                "moTrimRefSurface_c" => {
                    trim_detail(stream, record, &maker).map(|d| ("SurfaceTrimFeature", d))
                }
                _ => extension_detail(stream, record, &dims, &maker)
                    .map(|d| ("SurfaceExtendFeature", d)),
            };
            let translated = translated.map(|(object, detail)| {
                timeline.push(json!({"index": index, "name": node.name,
                    "objectType": object, "detail": detail}));
                last_modelling = Some(index);
                object
            });
            // The faces the extrusions before a scale made are elsewhere now.
            if class == "moScale_c" && !archive::suppressed(stream, node) {
                extruded.clear();
            }
            remember(
                &mut made,
                node,
                translated.as_ref().ok().map(|&object| (index, object)),
            );
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other(other_kind(class)),
                translated: translated.is_ok(),
                notes: match translated {
                    Ok("SurfaceExtendFeature") => vec![
                        "extended past its edges along the surface's own shape: whether the file does so was not read"
                            .to_owned(),
                    ],
                    Ok(_) => Vec::new(),
                    Err(e) => vec![e],
                },
            });
            continue;
        }
        // A surface extrusion: the walls along its sketch's drawn curves, a
        // surface body (mitcad#6547: what most surface cuts cut by).
        if class == "moExtruRefSurface_c" {
            let own_sketch = last_sketch
                .as_ref()
                .zip(unused.last())
                .filter(|(last, (l, _))| last.0 == l.0)
                .map(|(_, u)| u.clone());
            let dims = dimensions(&nodes, i, next);
            let value_of = |name: &str| {
                dims.iter()
                    .find(|d| d.name == name)
                    .and_then(|d| archive::dimension_value(stream, d))
                    .filter(|v| *v > 0.0)
            };
            let shared = nodes[i + 1..next].iter().any(|n| instance_name(&n.name));
            let translated = match own_sketch {
                Some(((sketch, _, normal, _), (s, _))) if !shared => {
                    surface_extent(stream, (node.end, span_end), end_tag, &value_of).and_then(
                        |(mut detail, along)| {
                            let curves: Vec<Value> = path_entities(sketch, &s)
                                .into_iter()
                                .map(|entity| json!({"_type": "PathEntity", "entity": entity}))
                                .collect();
                            if curves.is_empty() {
                                return Err("its sketch has no drawn curves".to_owned());
                            }
                            detail["isSolid"] = json!(false);
                            detail["operation"] = json!("NewBodyFeatureOperation");
                            detail["profile"] = Value::Array(curves);
                            let direction = if along { normal } else { normal.map(|v| -v) };
                            let mut item = json!({"index": index, "name": node.name,
                        "objectType": "ExtrudeFeature", "detail": detail,
                        "_f3d": {"extrude": {"direction_vector": direction}}});
                            match super::contours::starts_on_sketch_plane(
                                stream, node.end, span_end, start_tag,
                            ) {
                                Some(false) => {
                                    return Err(
                                        "it starts off its sketch's plane: not translated yet"
                                            .to_owned(),
                                    );
                                }
                                Some(true) => item["_f3d"]["extrude"]["start"] = json!(0),
                                None => {}
                            }
                            timeline.push(item);
                            last_modelling = Some(index);
                            Ok(())
                        },
                    )
                }
                Some(_) => Err(
                    "it uses a sketch an earlier feature uses too: not translated yet".to_owned(),
                ),
                None => Err("the sketch it uses was not read".to_owned()),
            };
            if translated.is_ok() {
                unused.pop();
            }
            remember(
                &mut made,
                node,
                translated.is_ok().then_some((index, "ExtrudeFeature")),
            );
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other(other_kind(class)),
                translated: translated.is_ok(),
                notes: translated.err().into_iter().collect(),
            });
            continue;
        }
        // A thicken that fills the volume its surfaces enclose, right after
        // a knit of them: the knit's stitch made that solid already where
        // the surfaces close up (the stored bodies check it). A thicken of
        // a wall right after a surface offset: that surface body made
        // solid by its thickness (`D1`), along the faces' normals (its side
        // is not read), a new body.
        if class == "moThicken_c" {
            let after_knit = timeline.last().is_some_and(|t| {
                t["objectType"] == "StitchFeature" && t["index"].as_i64() == last_modelling
            });
            let fills = thicken_fills(stream, node.end, span_end);
            let translated = match (fills, after_knit) {
                (Some(true), true) => Ok(()),
                (Some(true), false) => {
                    Err("it fills the volume of surfaces no knit before it closed".to_owned())
                }
                (Some(false), _) => {
                    let thickness = dimensions(&nodes, i, next)
                        .iter()
                        .find(|d| d.name == "D1")
                        .and_then(|d| archive::dimension_value(stream, d))
                        .filter(|t| *t > 0.0);
                    let surface = timeline.last().filter(|t| {
                        t["objectType"] == "SurfaceOffsetFeature"
                            && t["index"].as_i64() == last_modelling
                    });
                    match (thickness, surface.and_then(|t| t["index"].as_i64())) {
                        (Some(t), Some(producer)) => {
                            timeline.push(json!({"index": index, "name": node.name,
                                "objectType": "ThickenFeature",
                                "detail": {"body": {"kind": "body", "objectType": "BRepBody",
                                        "_f3d": {"producer": producer}},
                                    "thickness": {"kind": "parameter", "value": t * CM, "unit": "cm"}}}));
                            last_modelling = Some(index);
                            Ok(())
                        }
                        (None, _) => Err("its thickness was not read".to_owned()),
                        (_, None) => {
                            Err("it thickens a surface no surface offset before it made".to_owned())
                        }
                    }
                }
                (None, _) => Err("its record was not read".to_owned()),
            };
            // (A wall's thicken is an item of its own; a filling one is the
            // knit's solid.)
            let own_item = last_modelling == Some(index);
            placed.push((k, last_modelling.filter(|_| own_item && translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("thicken"),
                translated: translated.is_ok(),
                notes: match translated {
                    Ok(()) if own_item => Vec::new(),
                    Ok(()) => vec!["it fills the volume of the surfaces the knit before it closed: the knit's solid".to_owned()],
                    Err(e) => vec![e],
                },
            });
            continue;
        }
        // A move or copy of bodies: its transform and body from its record,
        // whether it copies from the stored bodies (`moves`).
        if class == "moMoveCopyBody_c" {
            let own = archive::u32_at(stream, node.end + 8).filter(|&f| f != u32::MAX);
            let maker = |id: u32| made.get(&id).and_then(|m| m.as_ref()).map(|m| m.index);
            let translated =
                super::moves::move_detail(stream, node.end, span_end, &stored.bodies, own, &maker)
                    .map(|mut detail| {
                        // It moved the part's one body as a whole: the
                        // replay looks at the stored body as it lay before
                        // it for the items before it (mitcad#6526).
                        if before_moves.iter().any(|(m, _)| *m == k) {
                            detail["_whole"] = json!(true);
                        }
                        // The faces the extrusions before it made moved
                        // away from their sketches.
                        let suppressed = suppressed_ids.contains(&node.id);
                        if !suppressed {
                            extruded.clear();
                        }
                        timeline.push(json!({"index": index, "name": node.name,
                            "objectType": "MoveFeature", "isSuppressed": suppressed,
                            "detail": detail}));
                        last_modelling = Some(index);
                    });
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("body operation"),
                translated: translated.is_ok(),
                notes: translated.err().into_iter().collect(),
            });
            continue;
        }
        // A deletion of bodies: those its record names go, or stay alone
        // (`remove_bodies`, mitcad#6526).
        if class == "moDeleteBody_c" {
            let maker = |id: u32| made.get(&id).and_then(|m| m.as_ref()).map(|m| m.index);
            let translated = super::remove_bodies::read(stream, node.end, span_end)
                .ok_or_else(|| "the bodies it deletes were not read".to_owned())
                .and_then(|deletion| super::remove_bodies::detail(&deletion, &maker))
                .map(|detail| {
                    timeline.push(json!({"index": index, "name": node.name,
                        "objectType": "RemoveFeature", "detail": detail}));
                    last_modelling = Some(index);
                });
            remember(
                &mut made,
                node,
                translated.is_ok().then_some((index, "RemoveFeature")),
            );
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("body operation"),
                translated: translated.is_ok(),
                notes: translated.err().into_iter().collect(),
            });
            continue;
        }
        // A wrap of the last sketch (its texts and curves) onto a face of
        // the bodies, raised or sunk by its depth (`wrap`, mitcad#2930).
        if class == "moEmboss_c" {
            let dims = dimensions(&nodes, i, next);
            let depth = dims
                .iter()
                .find(|d| d.name == "D1")
                .and_then(|d| archive::dimension_value(stream, d))
                .filter(|v| *v > 0.0);
            unused.clear();
            let translated = match (&last_sketch, depth) {
                (None, _) => Err("the sketch it wraps was not read".to_owned()),
                (_, None) => Err("its depth was not read".to_owned()),
                (_, Some(_)) if !solid_made => Err("there is no body to wrap onto".to_owned()),
                (Some((sketch_index, sketch_name, normal, _)), Some(depth)) => {
                    super::wrap::target(node.id, depth, *normal, &stored.faces).map(|target| {
                        let mut detail = super::wrap::emboss_detail(
                            &target,
                            depth,
                            (*sketch_index, sketch_name.as_str()),
                        );
                        // A text's letters: every one of the sketch's texts
                        // (the file wraps all its closed contours).
                        if let Some((s, _)) = &last_profile
                            && !s.texts.is_empty()
                        {
                            let ids: Vec<String> = (0..s.texts.len()).map(text_id).collect();
                            let letters: usize = s.texts.iter().map(|t| t.letters()).sum();
                            detail["_f3d_text_profiles"] =
                                json!({"texts": ids, "profiles": letters, "only": true});
                        } else if let Some((s, _)) = &last_profile {
                            // A sketch's closed curves, even-odd (a logo).
                            detail["_f3d_profile_loops"] = profile_loops(s);
                        }
                        timeline.push(json!({"index": index, "name": node.name,
                            "objectType": "EmbossFeature", "detail": detail}));
                        last_modelling = Some(index);
                    })
                }
            };
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("wrap"),
                translated: translated.is_ok(),
                notes: translated.err().into_iter().collect(),
            });
            continue;
        }
        if class == "moMirrorSolid_c" {
            let first = timeline.iter().find(|t| {
                t["objectType"] == "BaseFeature"
                    || t["detail"]["operation"] == "NewBodyFeatureOperation"
            });
            let first_body = first.and_then(|t| t["index"].as_i64());
            let imported_first = first.is_some_and(|t| t["objectType"] == "BaseFeature");
            let on_faces = timeline
                .iter()
                .filter(|t| {
                    t["objectType"] == "MirrorFeature" && t["detail"][SYMMETRY_PLANE] == true
                })
                .count();
            // A face of the body that the stored bodies' symmetry gives:
            // the plane it lay in, as a plane (the replay's body need not
            // have the face there when it mirrors: the face is gone from
            // the stored bodies, and the plane is what the file keeps of it
            // *(the private corpus: two double-ended bars whose body has no
            // face on that plane before the mirror)*).
            let mut by_symmetry = false;
            let plane = mirror::plane(stream, node.end, span_end)
                .map(|(origin, normal)| plane_reference(origin, normal))
                .or_else(|| {
                    let f = stored
                        .mirror_faces
                        .get(on_faces)
                        .filter(|_| imported_first)?;
                    by_symmetry = true;
                    Some(plane_reference(f.origin, f.normal))
                });
            let translated = match (first_body, plane) {
                (None, _) => Err("there is no body to mirror".to_owned()),
                (_, None) => Err(
                    "its plane was not read (a face of the body, whose geometry the file does not keep there)"
                        .to_owned(),
                ),
                (Some(producer), Some(plane)) => {
                    // The bodies its record pairs with their copies, which
                    // stay apart where it took none (`super::bodies`); else
                    // the first body, with its copy in it.
                    let told = body_lists
                        .originals(k)
                        .and_then(|b| bodies_began(&b, &placed, &timeline));
                    let combine =
                        told.is_none() || body_lists.of(k).is_none_or(|l| !l.took.is_empty());
                    let mut detail = json!({
                        "inputEntities": told.unwrap_or_else(|| {
                            vec![json!({"kind": "body", "objectType": "BRepBody",
                                        "_f3d": {"producer": producer}})]
                        }),
                        "patternEntityType": "BodiesPatternType",
                        "mirrorPlane": plane,
                        "isCombine": combine,
                    });
                    if by_symmetry {
                        detail[SYMMETRY_PLANE] = json!(true);
                    }
                    timeline.push(json!({"index": index, "name": node.name,
                        "objectType": "MirrorFeature", "detail": detail}));
                    last_modelling = Some(index);
                    Ok(())
                }
            };
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("mirror"),
                translated: translated.is_ok(),
                notes: translated.err().into_iter().collect(),
            });
            continue;
        }
        // A pattern by its class, or by its default name where its class
        // reference stays open *(the private corpus: 10 circular patterns
        // of 241 parts with patterns)*.
        let default_pattern = |prefix: &str| {
            class.is_empty()
                && node
                    .name
                    .strip_prefix(prefix)
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        };
        // A sketch-driven pattern: its copies at a sketch's points
        // (`pattern::at_points`), the dump's `PointPatternFeature`.
        if class == "moSketchPattern_c" || default_pattern("Sketch-Pattern") {
            let copies = pattern::stored_copies(node.id, &stored.faces);
            let result = if solid_made {
                pattern_inputs(stream, node, span_end, &made, &stored.faces, &[]).and_then(
                    |inputs| {
                        let mut detail = pattern::at_points(&copies)?;
                        detail["inputEntities"] = json!(inputs);
                        detail["patternEntityType"] = json!("FeaturesPatternType");
                        Ok(detail)
                    },
                )
            } else {
                Err("there is no body to copy".to_owned())
            };
            let mut notes = Vec::new();
            let result = match result {
                Err(e) if archive::suppressed(stream, node) => {
                    notes.push(format!(
                        "suppressed in the file: it comes in suppressed, without its definition ({e})"
                    ));
                    Ok(json!({}))
                }
                other => other,
            };
            let translated = result.map(|detail| {
                timeline.push(json!({"index": index, "name": node.name,
                    "objectType": "PointPatternFeature", "detail": detail}));
                last_modelling = Some(index);
            });
            remember(
                &mut made,
                node,
                translated.is_ok().then_some((index, "PointPatternFeature")),
            );
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            notes.extend(translated.as_ref().err().cloned());
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("sketch pattern"),
                translated: translated.is_ok(),
                notes,
            });
            continue;
        }
        let pattern_kind = match class {
            "moLPattern_c" => Some(true),
            "moCirPattern_c" => Some(false),
            _ if default_pattern("LPattern") => Some(true),
            _ if default_pattern("CirPattern") => Some(false),
            _ => None,
        };
        if let Some(linear) = pattern_kind {
            // A linear or circular pattern of the features whose faces it
            // copies (`pattern`).
            // The cosmetic threads its copies of a tapped hole carry follow
            // it, then its own dimensions and data *(the private corpus: a
            // circular pattern of eight tapped holes)*: its region runs past
            // them, its dimensions are those from its count on.
            let mut j = k + 1;
            while items.get(j).is_some_and(|&n| {
                nodes[n].class.as_deref() == Some("moDerivedCosmeticThread_c")
                    || nodes[n].name.starts_with("Hole Thread")
            }) {
                j += 1;
            }
            let region_next = items.get(j).copied().unwrap_or(nodes.len());
            let span_end = nodes.get(region_next).map_or(stream.len(), |n| n.start);
            let mut dims = dimensions(&nodes, i, region_next);
            if j > k + 1 {
                // The last thread's own dimensions come first: the
                // pattern's start at its count, the last `D1`.
                let own = dims.iter().rposition(|d| d.name == "D1").unwrap_or(0);
                dims.drain(..own);
            }
            // Its copies in the stored bodies, which settle the way its
            // directions go.
            let copies = pattern::stored_copies(node.id, &stored.faces);
            let listed = listed_features(stream, &nodes, &items, &placed, node.end, span_end);
            let result = if solid_made {
                pattern_inputs(stream, node, span_end, &made, &stored.faces, &listed).and_then(
                    |inputs| {
                        let mut detail = if linear {
                            pattern::linear(stream, node, span_end, &dims, &copies)
                        } else {
                            pattern::circular(stream, node, span_end, &dims, &copies)
                        }?;
                        if !linear && copies_first_body(&timeline, &inputs) {
                            detail["_combine_copies"] = json!(true);
                        }
                        // A pattern of holes: its copies' walls on the stored
                        // bodies, where each copy has one (mitcad#2929).
                        let hole_axis = |r: &Value| -> Option<[f64; 3]> {
                            let item = timeline
                                .get(usize::try_from(r["timeline_index"].as_i64()?).ok()?)?;
                            (item["objectType"] == "HoleFeature")
                                .then(|| {
                                    serde_json::from_value(item["detail"]["_ipt_direction"].clone())
                                        .ok()
                                })
                                .flatten()
                        };
                        let axes: Option<Vec<[f64; 3]>> = inputs.iter().map(hole_axis).collect();
                        let places: Vec<&Vec<i64>> =
                            copies.iter().fold(Vec::new(), |mut seen, c| {
                                if !seen.contains(&&c.place) {
                                    seen.push(&c.place);
                                }
                                seen
                            });
                        if let Some(along) = axes.as_deref().and_then(<[_]>::first)
                            && let Some(walls) =
                                hole_walls(&stored.faces, node.id, *along, &[], 0.0)
                            && !places.is_empty()
                            && walls.len() >= places.len()
                        {
                            detail["_cut_wall_points"] = json!(walls);
                        }
                        detail["inputEntities"] = json!(inputs);
                        detail["patternEntityType"] = json!("FeaturesPatternType");
                        // A pattern of some of a hole's cylinders copies those
                        // faces (`pattern::copied_cylinders`), as does one of
                        // the holes drawn in an extrusion's outline
                        // (`pattern::copied_holes`, mitcad#7117).
                        let (only, hole) = match &inputs[..] {
                            [only] if only["objectType"] == "HoleFeature" => {
                                (only["timeline_index"].as_i64(), true)
                            }
                            [only] if only["objectType"] == "ExtrudeFeature" => {
                                (only["timeline_index"].as_i64(), false)
                            }
                            _ => (None, false),
                        };
                        let seed = only.and_then(|index| {
                            made.iter().find_map(|(id, m)| {
                                m.as_ref().filter(|m| m.index == index).map(|_| *id)
                            })
                        });
                        if let Some(faces) = seed.and_then(|s| {
                            if hole {
                                pattern::copied_cylinders(node.id, s, &stored.faces)
                            } else {
                                pattern::copied_holes(node.id, s, &stored.faces)
                            }
                        }) {
                            detail["inputEntities"] = json!(faces);
                            detail["patternEntityType"] = json!("FacesPatternType");
                            // (Copies of faces change the body they are of.)
                            if let Some(d) = detail.as_object_mut() {
                                d.remove("_combine_copies");
                            }
                        }
                        Ok(detail)
                    },
                )
            } else {
                Err("there is no body to copy".to_owned())
            };
            let object_type = if linear {
                "RectangularPatternFeature"
            } else {
                "CircularPatternFeature"
            };
            // A pattern suppressed in the configuration changes no stored
            // body (none of its copies is stored, so its copied features
            // and directions may not be read): it comes in suppressed
            // without the definition not read, which the replay keeps as
            // a suppressed placeholder.
            let mut notes = Vec::new();
            // Copies of features that changed nothing, none of them
            // stored: it changed nothing either.
            let copies_unchanged = copies.is_empty() && {
                let seeds = pattern_seed_ids(stream, node, span_end, &made, &stored.faces);
                !seeds.is_empty() && seeds.iter().all(|s| unchanged_ids.contains(s))
            };
            let result = match result {
                Err(e) if archive::suppressed(stream, node) => {
                    notes.push(format!(
                        "suppressed in the file: it comes in suppressed, without its definition ({e})"
                    ));
                    Ok(json!({}))
                }
                // Its definition not read: it comes in suppressed without.
                Err(e) if copies_unchanged => {
                    unchanged_ids.push(node.id);
                    unchanged_names.push(node.name.clone());
                    suppressed_names.push(node.name.clone());
                    Err(format!("{UNCHANGED} ({e})"))
                }
                other => other,
            };
            // Its definition read (its features came in suppressed with
            // theirs, as they failed in the file): suppressed with it
            // (mitcad#2929).
            let failed_in_file = copies_unchanged && notes.is_empty() && result.is_ok();
            let translated = result.map(|detail| {
                let mut item = json!({"index": index, "name": node.name,
                    "objectType": object_type, "detail": detail});
                if failed_in_file {
                    item["isSuppressed"] = json!(true);
                    item["healthState"] = json!(FAILED_IN_FILE);
                    unchanged_ids.push(node.id);
                    notes.push(UNCHANGED.to_owned());
                }
                timeline.push(item);
                last_modelling = Some(index);
            });
            remember(
                &mut made,
                node,
                translated.is_ok().then_some((index, object_type)),
            );
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            notes.extend(translated.as_ref().err().cloned());
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other(if linear {
                    "linear pattern"
                } else {
                    "circular pattern"
                }),
                translated: translated.is_ok(),
                notes,
            });
            continue;
        }
        // A mirror of features (one whose class stays open by its default
        // name, when it keeps the list of features it copies).
        let mirror_class = class == "moMirrorPattern_c"
            || (class.is_empty()
                && node.name.starts_with("Mirror")
                && mirror::copied(stream, node.end, span_end).is_some());
        if mirror_class {
            // Its region: up to the next item that is not one of its derived
            // cosmetic threads.
            let mut j = k + 1;
            while items.get(j).is_some_and(|&n| {
                nodes[n].class.as_deref() == Some("moDerivedCosmeticThread_c")
                    || nodes[n].name.starts_with("Hole Thread")
            }) {
                j += 1;
            }
            let region_end = items
                .get(j)
                .and_then(|&n| nodes.get(n))
                .map_or(stream.len(), |n| n.start);
            let read = mirror_detail(
                stream,
                &nodes,
                &items,
                &placed,
                node.end,
                region_end,
                (node.id, &stored.faces),
            );
            let translated = match read {
                Ok(detail) if solid_made => {
                    timeline.push(json!({"index": index, "name": node.name,
                        "objectType": "MirrorFeature", "detail": detail}));
                    last_modelling = Some(index);
                    Ok(())
                }
                Ok(_) => Err("there is no body to mirror".to_owned()),
                Err(e) => Err(e),
            };
            remember(
                &mut made,
                node,
                translated.is_ok().then_some((index, "MirrorFeature")),
            );
            placed.push((k, last_modelling.filter(|_| translated.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("mirror"),
                translated: translated.is_ok(),
                notes: translated.err().into_iter().collect(),
            });
            continue;
        }
        if matches!(
            class,
            "moHelix_c" | "moCompositeCurve_c" | "moRefCurve_c" | "mo3DProfileFeature_c"
        ) {
            // Curves a sweep runs along (`super::curves`): they make no
            // body, their paths are kept for the sweeps.
            let wires = || super::curves::wires(stream, node.end, span_end);
            let path = match class {
                "moHelix_c" => super::curves::helix_path(&wires()),
                // A 3D sketch's own curves (`super::sketch3d`).
                "mo3DProfileFeature_c" => {
                    super::sketch3d::path(&sketch::segments_3d(stream, node.end, span_end))
                }
                _ => super::curves::composite_path(&wires()),
            };
            if let Some(id) = archive::u32_at(stream, node.end + 8) {
                curve_paths.push((id, path));
            }
            continue;
        }
        if matches!(class, "moSweep_c" | "moSweepCut_c") {
            // A sweep of its profile's sketch along its path, both named
            // by their features' ids (`super::curves`).
            let cut = class == "moSweepCut_c";
            let ids: Vec<u32> = sketches_by_id
                .iter()
                .map(|s| s.0)
                .chain(curve_paths.iter().map(|c| c.0))
                .collect();
            let named = super::curves::named_features(stream, node.end, span_end, &ids);
            let sketch_of = |id: u32| sketches_by_id.iter().find(|s| s.0 == id);
            // A sweep of a circle about its path (no profile sketch): the
            // path and the circle's diameter, its dimension `D3`
            // (mitcad#6526; the private corpus: two rounds along curves).
            let diameter = dimensions(&nodes, i, next)
                .into_iter()
                .find(|d| d.name == "D3")
                .and_then(|d| archive::dimension_value(stream, d))
                .filter(|v| *v > 0.0);
            let round = match (&named[..], diameter) {
                (&[path], Some(diameter)) => curve_paths
                    .iter()
                    .find(|c| c.0 == path)
                    .map(|(_, p)| (p.clone(), diameter)),
                _ => None,
            };
            let object = if round.is_some() {
                "PipeFeature"
            } else {
                "SweepFeature"
            };
            let detail = (|| -> Result<Value, String> {
                if let Some((path, diameter)) = &round {
                    return Ok(json!({"path": {"_fixed_path": path.clone()?},
                        "sectionType": "CircularPipeSectionType", "isHollow": false,
                        "sectionSize": {"kind": "parameter", "value": diameter * CM,
                                        "unit": "cm"}}));
                }
                let at = named
                    .iter()
                    .position(|id| sketch_of(*id).is_some())
                    .ok_or("its profile's sketch was not read")?;
                let (_, sketch_index, sketch_name, _) =
                    sketch_of(named[at]).ok_or("its profile's sketch was not read")?;
                let path_id = *named.get(at + 1).ok_or("its path was not read")?;
                let path = if let Some((_, p)) = curve_paths.iter().find(|c| c.0 == path_id) {
                    json!({"_fixed_path": p.clone()?})
                } else if let Some((_, index, _, s)) = sketch_of(path_id) {
                    let curves = path_entities(*index, s);
                    if curves.is_empty() {
                        return Err("its path's sketch has no curves".into());
                    }
                    json!(curves)
                } else {
                    return Err("its path is not a sketch, a helix or a composite curve".into());
                };
                Ok(json!({"isSolid": true, "path": path,
                    "profile": [{"kind": "profile", "sketch": sketch_name,
                                 "sketch_timeline_index": sketch_index}]}))
            })();
            let notes = match detail {
                Ok(_) if cut && !solid_made => Err("there is no body to cut".to_owned()),
                Ok(mut d) => {
                    d["operation"] = json!(if cut {
                        "CutFeatureOperation"
                    } else if solid_made {
                        "JoinFeatureOperation"
                    } else {
                        "NewBodyFeatureOperation"
                    });
                    solid_made = true;
                    timeline.push(json!({"index": index, "name": node.name,
                        "objectType": object, "detail": d}));
                    last_modelling = Some(index);
                    Ok(())
                }
                Err(e) => Err(e),
            };
            remember(&mut made, node, notes.is_ok().then_some((index, object)));
            placed.push((k, last_modelling.filter(|_| notes.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("sweep"),
                translated: notes.is_ok(),
                notes: notes.err().into_iter().collect(),
            });
            continue;
        }
        if matches!(
            class,
            "moBlend_c" | "moBlendCut_c" | "moNetBlend_c" | "moNetBlendCut_c"
        ) {
            // A loft through the sketches its record names, along the curves
            // of its guides' (`super::lofts`, mitcad#6526); a boundary
            // feature between two sections, both free, is one too
            // (`super::boundary`, mitcad#6547).
            let boundary = class.starts_with("moNet");
            let cut = class.ends_with("Cut_c");
            let ids: Vec<u32> = sketches_by_id
                .iter()
                .map(|s| s.0)
                .chain(curve_paths.iter().map(|c| c.0))
                .collect();
            let sketch_of = |id: &u32| sketches_by_id.iter().find(|s| s.0 == *id);
            let read = if boundary {
                super::boundary::read(stream, node.end, span_end, &ids)
            } else {
                super::lofts::read(stream, node.end, span_end, &ids)
            };
            let detail = read.and_then(|loft| {
                let sections = loft
                    .sections
                    .iter()
                    .enumerate()
                    .map(|(k, id)| {
                        let (_, index, name, _) =
                            sketch_of(id).ok_or("a section of it is a 3D sketch")?;
                        Ok(
                            json!({"index": k, "entity": {"kind": "profile", "sketch": name,
                                  "sketch_timeline_index": index}}),
                        )
                    })
                    .collect::<Result<Vec<Value>, String>>()?;
                let guides = loft
                    .guides
                    .iter()
                    .map(
                        |id| match (sketch_of(id), curve_paths.iter().find(|c| c.0 == *id)) {
                            (Some((_, index, _, s)), _) => Ok(json!(path_entities(*index, s))),
                            (None, Some((_, path))) => Ok(json!({"_fixed_path": path.clone()?})),
                            _ => Err("a guide curve of it is not a sketch read".to_owned()),
                        },
                    )
                    .collect::<Result<Vec<Value>, String>>()?;
                let mut detail = json!({"isSolid": true, "isClosed": false,
                    "loftSections": sections});
                if !guides.is_empty() {
                    detail["centerLineOrRails"] = json!(guides);
                    detail["centerLineOrRails.isCenterLine"] = json!(false);
                }
                Ok((detail, loft))
            });
            let mut used: Vec<i64> = Vec::new();
            let notes = match detail {
                Ok(_) if cut && !solid_made => Err("there is no body to cut".to_owned()),
                Ok((mut d, loft)) => {
                    d["operation"] = json!(if cut {
                        "CutFeatureOperation"
                    } else if solid_made {
                        "JoinFeatureOperation"
                    } else {
                        "NewBodyFeatureOperation"
                    });
                    solid_made = true;
                    used.extend(
                        loft.sections
                            .iter()
                            .chain(&loft.guides)
                            .filter_map(|id| Some(sketch_of(id)?.1)),
                    );
                    timeline.push(json!({"index": index, "name": node.name,
                        "objectType": "LoftFeature", "detail": d}));
                    last_modelling = Some(index);
                    Ok(if loft.connectors {
                        vec![
                            "the points of its sections it joins are not read: their corners are joined in order"
                                .to_owned(),
                        ]
                    } else {
                        Vec::new()
                    })
                }
                Err(e) => Err(e),
            };
            // The sketches it takes are taken.
            unused.retain(|((u, ..), _)| !used.contains(u));
            remember(
                &mut made,
                node,
                notes.is_ok().then_some((index, "LoftFeature")),
            );
            placed.push((k, last_modelling.filter(|_| notes.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other(other_kind(class)),
                translated: notes.is_ok(),
                notes: notes.unwrap_or_else(|e| vec![e]),
            });
            continue;
        }
        if matches!(class, "moShell_c" | "moDraft_c") {
            // Shells and drafts: `super::dressup`.
            let draft = class == "moDraft_c";
            let dims = dimensions(&nodes, i, next);
            let value = dims
                .iter()
                .find(|d| d.name == "D1")
                .and_then(|d| archive::dimension_value(stream, d));
            // The features after it (each node's id follows its code).
            let later: Vec<u32> = nodes[i + 1..]
                .iter()
                .filter_map(|n| archive::u32_at(stream, n.end + 8))
                .collect();
            let result = if draft {
                let free_form = |face: &super::faces::StoredFace| {
                    let k = stored.faces.iter().position(|f| std::ptr::eq(f, face))?;
                    let &(body, place) = stored.final_at.get(k)?;
                    super::faces::free_form(stored.final_bodies.get(body)?, place)
                };
                super::dressup::draft(
                    stream,
                    node.end,
                    span_end,
                    value,
                    &stored.faces,
                    &later,
                    &free_form,
                )
                .map(|d| (d, Vec::new()))
            } else {
                // Its removed faces' records lie before its thickness.
                let records_end = dims.first().map_or(span_end, |d| d.start);
                let id = archive::u32_at(stream, node.end + 8);
                super::dressup::shell(
                    stream,
                    (node.end, records_end),
                    id,
                    value,
                    &stored.faces,
                    &later,
                )
            };
            let (kind, object) = if draft {
                ("draft", "DraftFeature")
            } else {
                ("shell", "ShellFeature")
            };
            let notes = match result {
                Ok((detail, notes)) if solid_made => {
                    timeline.push(json!({"index": index, "name": node.name,
                        "objectType": object, "detail": detail}));
                    last_modelling = Some(index);
                    Ok(notes)
                }
                Ok(_) => Err("there is no body to change".to_owned()),
                Err(e) => Err(e),
            };
            remember(&mut made, node, notes.is_ok().then_some((index, object)));
            placed.push((k, last_modelling.filter(|_| notes.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other(kind),
                translated: notes.is_ok(),
                notes: notes.unwrap_or_else(|e| vec![e]),
            });
            continue;
        }
        if super::sheet::passive(class) {
            sheet_node = Some(node.start);
        }
        if class == "moEdgeFlange_c" {
            // An edge flange on a free end of a contour's sheet
            // (`super::sheet::edge_flange`), its bend the item after its
            // profile sketch (`EdgeBend<n>`, `moOneBend_c`).
            let bends: Vec<usize> = items[k + 1..]
                .iter()
                .copied()
                .take(3)
                .filter(|&b| {
                    nodes[b].class.as_deref() == Some("moOneBend_c")
                        || nodes[b].name.starts_with("EdgeBend")
                })
                .collect();
            let last = bends
                .last()
                .and_then(|b| items.iter().position(|x| x == b))
                .unwrap_or(k);
            let after = items.get(last + 1).copied().unwrap_or(nodes.len());
            let values: Vec<f64> = dimensions(&nodes, i, after)
                .iter()
                .filter_map(|d| archive::dimension_value(stream, d))
                .chain(sheet_dimensions(&nodes, i, stream))
                .collect();
            let from = node.start;
            let to = nodes.get(after).map_or(stream.len(), |n| n.start);
            let span = &stream[from..to.max(from)];
            let kept = |v: f64| {
                values.iter().any(|x| (x - v).abs() <= 1e-5)
                    || super::sheet::kept(span, v).is_some()
            };
            let result = match (&sheet_base, archive::u32_at(stream, node.end + 8)) {
                (None, _) => Err(
                    "an edge flange on a sheet no contour base flange read made is not translated yet"
                        .to_owned(),
                ),
                (_, None) => Err("its feature id was not read".to_owned()),
                (Some(base), Some(id)) => {
                    super::sheet::edge_flange(base, id, &bends_ids(&nodes, &bends, stream), &stored.faces, &kept)
                }
            };
            let notes = result.map(|detail| {
                timeline.push(json!({"index": index, "name": node.name,
                    "objectType": "SheetMetalFlangeFeature", "detail": detail}));
                last_modelling = Some(index);
                owned.extend(bends.iter().copied());
                // Its profile sketch between it and its bend is its own, as
                // a hole's placement sketches are (the flange is read from
                // its faces, mitcad#4797: `Эскиз9`, whose plane is the
                // flange's edge's, not a plane record).
                if !bends.is_empty() {
                    owned.extend(
                        items[k + 1..last]
                            .iter()
                            .copied()
                            .filter(|b| !bends.contains(b)),
                    );
                }
                Vec::new()
            });
            remember(
                &mut made,
                node,
                notes.is_ok().then_some((index, "SheetMetalFlangeFeature")),
            );
            placed.push((k, last_modelling.filter(|_| notes.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("sheet metal"),
                translated: notes.is_ok(),
                notes: notes.unwrap_or_else(|e| vec![e]),
            });
            continue;
        }
        if class == "moSMBaseFlange_c" {
            // A base flange of a closed profile: a plate through the
            // sheet's thickness (`super::sheet`); one its bends follow
            // (`BaseBend<n>`), a contour, whether or not its sketch closes
            // (a rectangle of which the walls take three sides).
            let bent = items.get(k + 1).is_some_and(|&b| {
                nodes[b].class.as_deref() == Some("moSketchBend_c")
                    || nodes[b].name.starts_with("BaseBend")
            });
            let result = match &last_sketch {
                None => Err("the sketch it uses was not read".to_owned()),
                // A base flange after the sheet's body: a tab joined to it.
                Some((sketch_index, sketch_name, _, _)) if solid_made => match &last_profile {
                    Some((s, frame)) if super::sheet::closed(s) => {
                        archive::u32_at(stream, node.end + 8)
                            .ok_or_else(|| "its feature id was not read".to_owned())
                            .and_then(|id| super::sheet::tab_side(id, frame, &stored.faces))
                            .map(|side| {
                                super::sheet::tab_detail(
                                    json!([{"kind": "profile", "sketch": sketch_name,
                                        "sketch_timeline_index": sketch_index}]),
                                    profile_loops(s),
                                    frame,
                                    side,
                                )
                            })
                    }
                    Some(_) => Err("a tab of an open profile is not translated yet".to_owned()),
                    None => Err("the sketch it uses was not read".to_owned()),
                },
                Some((sketch_index, sketch_name, _, _)) => match &last_profile {
                    Some((s, frame)) if !bent && super::sheet::closed(s) => {
                        // The sheet metal node before it and its own span
                        // keep the thickness its faces show.
                        let from = sheet_node.unwrap_or(node.start);
                        archive::u32_at(stream, node.end + 8)
                            .ok_or_else(|| "its feature id was not read".to_owned())
                            .and_then(|id| super::sheet::plate(id, frame, &stored.faces))
                            .and_then(|(thickness, side)| {
                                super::sheet::kept(&stream[from..span_end.min(stream.len())], thickness)
                                    .filter(|_| super::sheet::thin(s, thickness))
                                    .map(|t| (t, side))
                                    .ok_or_else(|| {
                                        "its faces' distance is no sheet thickness the file keeps: a plate is not what it made".to_owned()
                                    })
                            })
                            .and_then(|(thickness, side)| {
                                let k_factor = sheet_k_factor(&nodes, i, stream);
                                super::sheet::face_detail(
                                    json!([{"kind": "profile", "sketch": sketch_name,
                                        "sketch_timeline_index": sketch_index}]),
                                    profile_loops(s),
                                    frame,
                                    thickness,
                                    side,
                                    k_factor,
                                )
                                .inspect(|_| {
                                    sheet_thickness = Some(thickness);
                                    sheet_plate = super::sheet::Plate::of(
                                        node.id, frame, thickness, side, k_factor,
                                    );
                                })
                            })
                    }
                    // An open profile: a contour with bends, its bends the
                    // items right after it (`BaseBend<n>`).
                    Some((s, frame)) => {
                        let bends: Vec<usize> = items[k + 1..]
                            .iter()
                            .copied()
                            .take_while(|&b| {
                                nodes[b].class.as_deref() == Some("moSketchBend_c")
                                    || nodes[b].name.starts_with("BaseBend")
                            })
                            .collect();
                        let last = bends
                            .last()
                            .map_or(k, |b| items.iter().position(|x| x == b).unwrap_or(k));
                        let after = items.get(last + 1).copied().unwrap_or(nodes.len());
                        let dims = dimensions(&nodes, i, after);
                        // The bends' radius: each bend's first dimension,
                        // one for all, its cylinders on the stored bodies
                        // of that radius inside.
                        let radii: Vec<f64> = bends
                            .iter()
                            .filter_map(|&b| {
                                let next_b = items
                                    .iter()
                                    .position(|&x| x == b)
                                    .and_then(|p| items.get(p + 1))
                                    .copied()
                                    .unwrap_or(nodes.len());
                                dimensions(&nodes, b, next_b)
                                    .into_iter()
                                    .find(|d| d.name == "D1")
                                    .and_then(|d| archive::dimension_value(stream, d))
                            })
                            .collect();
                        let k_factor = sheet_k_factor(&nodes, i, stream);
                        let feature = archive::u32_at(stream, node.end + 8);
                        let result = feature
                            .ok_or_else(|| "its feature id was not read".to_owned())
                            .and_then(|id| super::sheet::contour(s, frame, id, &stored.faces))
                            .and_then(|c| {
                                if c.lines() != bends.len() + 1 {
                                    return Err(format!(
                                        "its chain of {} lines does not fit its {} bends",
                                        c.lines(),
                                        bends.len()
                                    ));
                                }
                                // The bends' inside radius: their cylinders
                                // on the stored bodies (named by the bends'
                                // ids or by its own), a value the file keeps
                                // (a bend's, its own or the sheet metal
                                // node's dimension). A chain of one line has
                                // no bend (mitcad#5489).
                                let radius = if c.lines() > 1 {
                                    let mut ids = bends_ids(&nodes, &bends, stream);
                                    ids.extend(feature);
                                    let radius = super::sheet::bend_radius(&ids, c.thickness, &stored.faces)
                                        .ok_or_else(|| "its bends' cylinders on the stored bodies are not of one radius".to_owned())?;
                                    let kept = radii
                                        .iter()
                                        .copied()
                                        .chain(dims.iter().filter_map(|d| archive::dimension_value(stream, d)))
                                        .chain(sheet_dimensions(&nodes, i, stream))
                                        .any(|v| (v - radius).abs() <= 1e-5);
                                    if !kept {
                                        return Err("its bends' radius is no value the file keeps".to_owned());
                                    }
                                    Some(radius)
                                } else {
                                    None
                                };
                                // An arc of its profile is the bend there, of
                                // the arc's radius: its cylinders show it
                                // (mitcad#5489).
                                if radius.is_some_and(|r| c.arcs.iter().any(|a| (a - r).abs() > 1e-5)) {
                                    return Err("an arc of its profile makes a bend of another radius than its bends' cylinders on the stored bodies".to_owned());
                                }
                                // Its thickness is a value the sheet metal
                                // node before it or its own span keeps.
                                let from = sheet_node.unwrap_or(node.start);
                                let to = nodes.get(after).map_or(stream.len(), |n| n.start);
                                if super::sheet::kept(&stream[from..to.max(from)], c.thickness).is_none() {
                                    return Err("its walls' distance is not a thickness the file keeps".to_owned());
                                }
                                // A width its own faces do not show: the
                                // stored bodies' extent along the normal,
                                // a value its own span keeps (its parameters
                                // up to the next feature of the tree,
                                // mitcad#5489).
                                if c.width_from_body {
                                    let own_end = flange_span_end(&nodes, bends.last().copied().unwrap_or(i))
                                        .map_or(to, |n| nodes[n].start);
                                    let across = c.width.1 - c.width.0;
                                    if super::sheet::kept(&stream[node.start..own_end.max(node.start)], across).is_none() {
                                        return Err("its width was not seen on the stored bodies: later features took the faces at its ends, and the bodies' extent across its sketch plane is no width the file keeps".to_owned());
                                    }
                                }
                                let detail = super::sheet::contour_detail(
                                    json!([{"kind": "profile", "sketch": sketch_name,
                                        "sketch_timeline_index": sketch_index}]),
                                    &c,
                                    radius,
                                    k_factor,
                                )?;
                                sheet_base = feature.and_then(|f| super::sheet::Base::of(s, frame, &c, f));
                                sheet_thickness = Some(c.thickness);
                                Ok(detail)
                            });
                        if result.is_ok() {
                            owned.extend(bends.iter().copied());
                        }
                        result
                    }
                    None => Err("the sketch it uses was not read".to_owned()),
                },
            };
            let notes = result.map(|detail| {
                timeline.push(json!({"index": index, "name": node.name,
                    "objectType": "SheetMetalFaceFeature", "detail": detail}));
                last_modelling = Some(index);
                solid_made = true;
                added_ids.extend(archive::u32_at(stream, node.end + 8));
                vec!["its thickness and side from its faces on the stored bodies".to_owned()]
            });
            unused.clear();
            remember(
                &mut made,
                node,
                notes.is_ok().then_some((index, "SheetMetalFaceFeature")),
            );
            placed.push((k, last_modelling.filter(|_| notes.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("sheet metal"),
                translated: notes.is_ok(),
                notes: notes.unwrap_or_else(|e| vec![e]),
            });
            continue;
        }
        if class == "moSM3dBend_c" {
            // A sketched bend of the plate (`super::sheet::sketched_bend`,
            // mitcad#6212) along the line of the sketch before it. Its bend
            // (`moOneBend_c` right after it) is part of it, not a feature of
            // its own (mitcad#5923).
            let bends: Vec<usize> = items[k + 1..]
                .iter()
                .copied()
                .take_while(|&b| nodes[b].class.as_deref() == Some("moOneBend_c"))
                .collect();
            owned.extend(bends.iter().copied());
            let after = items
                .get(k + 1 + bends.len())
                .copied()
                .unwrap_or(nodes.len());
            // Its bend's inside radius (`D1`), angle (`D4`) and K-factor
            // (`D2`, a scaler parameter): the first of each name.
            let dims = dimensions(&nodes, i, after);
            let value = |name: &str, class: Option<&str>| {
                dims.iter()
                    .find(|d| d.name == name && class.is_none_or(|c| d.class.as_deref() == Some(c)))
                    .and_then(|d| archive::dimension_value(stream, d))
            };
            let bend = super::sheet::SketchedBend {
                feature: node.id,
                bends: bends_ids(&nodes, &bends, stream),
                radius: value("D1", None),
                angle: value("D4", Some("moAngleParameter_c")),
                k_factor: value("D2", Some("moScalerParameter_c"))
                    .filter(|k| *k > 0.0 && *k <= 1.0),
            };
            let result = match (&sheet_plate, &last_sketch, &last_profile) {
                (None, _, _) => Err(
                    "a sketched bend on a sheet no flat base flange read made is not translated yet"
                        .to_owned(),
                ),
                (Some(plate), Some((sketch_index, sketch_name, _, _)), Some((s, frame))) => {
                    super::sheet::sketched_bend(
                        plate,
                        &bend,
                        s,
                        frame,
                        json!({"name": sketch_name, "timeline_index": sketch_index}),
                        &stored.faces,
                    )
                }
                _ => Err("the sketch it uses was not read".to_owned()),
            };
            let notes = result.map(|detail| {
                timeline.push(json!({"index": index, "name": node.name,
                    "objectType": "SheetMetalFoldFeature", "detail": detail}));
                last_modelling = Some(index);
                vec![
                    "its fixed side, its direction and its place against its line from its faces on the stored bodies"
                        .to_owned(),
                ]
            });
            unused.clear();
            remember(
                &mut made,
                node,
                notes.is_ok().then_some((index, "SheetMetalFoldFeature")),
            );
            placed.push((k, last_modelling.filter(|_| notes.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other(other_kind(class)),
                translated: notes.is_ok(),
                notes: notes.unwrap_or_else(|e| vec![e]),
            });
            continue;
        }
        if class == "moFlattenBends_c" {
            // Insert bends (`super::insert_bends`, mitcad#5444): its bends
            // (`RoundBend<n>`, `SharpBend<n>`, `moOneBend_c`) and the sketch
            // of its sharp state follow it up to its Process-Bends
            // (`moProcessBends_c`), the sketch of its flat state right after
            // that; all of them its own.
            let process = items[k + 1..]
                .iter()
                .position(|&b| {
                    nodes[b].class.as_deref() == Some("moProcessBends_c")
                        || nodes[b].name.starts_with("Process-Bends")
                })
                .map(|p| k + 1 + p);
            let mut own: Vec<usize> = Vec::new();
            if let Some(p) = process {
                own.extend(items[k + 1..=p].iter().copied());
                if let Some(&f) = items.get(p + 1)
                    && nodes[f].name.starts_with("Flat-Sketch")
                {
                    own.push(f);
                }
            }
            let sharp = own.iter().any(|&b| nodes[b].name.starts_with("SharpBend"));
            let last = own
                .last()
                .and_then(|b| items.iter().position(|x| x == b))
                .unwrap_or(k);
            let after = items.get(last + 1).copied().unwrap_or(nodes.len());
            let to = nodes.get(after).map_or(stream.len(), |n| n.start);
            let from = sheet_node.map_or(node.start, |s| s.min(node.start));
            // The thickness is a value its own span (from the sheet metal
            // node before it) or a sheet metal node's keeps.
            let kept = |v: f64| {
                super::sheet::kept(&stream[from..to.max(from)], v).is_some()
                    || items.iter().enumerate().any(|(p, &j)| {
                        matches!(
                            nodes[j].class.as_deref(),
                            Some("moSheetMetal_c" | "moTemplateSheetMetal_c")
                        ) && {
                            let end = items
                                .get(p + 1)
                                .and_then(|&n| nodes.get(n))
                                .map_or(stream.len(), |n| n.start);
                            super::sheet::kept(&stream[nodes[j].start..end.max(nodes[j].start)], v)
                                .is_some()
                        }
                    })
            };
            let result = if process.is_none() {
                Err("the feature that folds its bends back was not found after it".to_owned())
            } else if !solid_made {
                Err("there is no body to bend".to_owned())
            } else if sharp {
                Err(
                    "it bends sharp edges of the body: only the insert bends of a curved wall are translated yet"
                        .to_owned(),
                )
            } else if stored.moved_bodies || stored.bodies.len() != 1 {
                Err("its body is not the one stored body: the wall it bends is not read".to_owned())
            } else {
                super::insert_bends::wall(&stored.faces, &stored.surface_points).and_then(|wall| {
                    if !kept(wall.thickness) {
                        return Err(
                            "its wall's thickness is no sheet thickness the file keeps".to_owned()
                        );
                    }
                    if let Some(g) = wall.gap.filter(|g| !kept(*g)) {
                        return Err(format!(
                            "the gap of its rip ({:.3} mm) is no value the file keeps",
                            g * 1000.0
                        ));
                    }
                    let k_factor = sheet_k_factor(&nodes, i, stream);
                    Ok((
                        super::insert_bends::convert_detail(&wall, k_factor),
                        wall.thickness,
                    ))
                })
            };
            let notes = result.map(|(detail, thickness)| {
                timeline.push(json!({"index": index, "name": node.name,
                    "objectType": "SheetMetalConvertFeature", "detail": detail}));
                last_modelling = Some(index);
                owned.extend(own.iter().copied());
                sheet_thickness = Some(thickness);
                vec!["its wall and thickness from the stored body".to_owned()]
            });
            remember(
                &mut made,
                node,
                notes.is_ok().then_some((index, "SheetMetalConvertFeature")),
            );
            placed.push((k, last_modelling.filter(|_| notes.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other("sheet metal"),
                translated: notes.is_ok(),
                notes: notes.unwrap_or_else(|e| vec![e]),
            });
            continue;
        }
        if class == "moMoveFace_c" {
            // A Move Face, by its own record (`super::move_face`): faces
            // offset, moved along a direction or turned about an axis.
            let moved = if !solid_made {
                Err("there is no body to change".to_owned())
            } else if stored.moved_bodies {
                Err("a body of the part is placed by a move: not translated yet".to_owned())
            } else {
                match face_moves.iter().position(|(m, _)| *m == k) {
                    Some(at) => face_moves[at]
                        .1
                        .as_ref()
                        .map_err(Clone::clone)
                        .and_then(|m| {
                            let read =
                                |moves: &[(usize, Result<super::move_face::Moved, String>)]| {
                                    moves
                                        .iter()
                                        .filter_map(|(_, m)| m.as_ref().ok().cloned())
                                        .collect::<Vec<_>>()
                                };
                            super::move_face::detail(
                                m,
                                &read(&face_moves[..at]),
                                &read(&face_moves[at + 1..]),
                                stored,
                                &extruded,
                            )
                        }),
                    None => Err("its record was not read".to_owned()),
                }
            };
            let notes = moved.map(|(object, detail)| {
                timeline.push(json!({"index": index, "name": node.name,
                    "objectType": object, "detail": detail}));
                last_modelling = Some(index);
                object
            });
            remember(
                &mut made,
                node,
                notes.as_ref().ok().map(|&object| (index, object)),
            );
            placed.push((k, last_modelling.filter(|_| notes.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other(other_kind(class)),
                translated: notes.is_ok(),
                notes: notes.err().into_iter().collect(),
            });
            continue;
        }
        if matches!(class, "moPLine_c" | "moRib_c") {
            // A split line and a rib: by their sketch and the stored faces
            // they made (`super::on_faces`).
            let split = class == "moPLine_c";
            let sketches: Vec<super::on_faces::Placed> = sketches_by_id
                .iter()
                .zip(&sketch_frames)
                .map(
                    |((_, index, name, sketch), frame)| super::on_faces::Placed {
                        index: *index,
                        name,
                        sketch,
                        frame,
                    },
                )
                .collect();
            let result = if stored.moved_bodies {
                Err("a body of the part is placed by a move: not translated yet".to_owned())
            } else if !solid_made {
                Err("there is no body to change".to_owned())
            } else if split {
                super::on_faces::split_line(node.id, &stored.faces, &sketches, &|f| {
                    stored.face_reference(f)
                })
            } else {
                sketches
                    .last()
                    .ok_or_else(|| "its sketch was not read".to_owned())
                    .and_then(|s| super::on_faces::rib(node.id, &stored.faces, s))
            };
            let object = if split {
                "SplitFaceFeature"
            } else {
                "RibFeature"
            };
            // The sketch it takes is taken.
            let taken = result.as_ref().ok().and_then(|d| {
                let sketch = if split {
                    &d["splittingTool"][0]
                } else {
                    &d["ribCurves"][0]["entity"]
                };
                sketch["sketch_timeline_index"].as_i64()
            });
            let notes = result.map(|detail| {
                timeline.push(json!({"index": index, "name": node.name,
                    "objectType": object, "detail": detail}));
                last_modelling = Some(index);
            });
            if let Some(t) = taken {
                unused.retain(|((u, ..), _)| *u != t);
            }
            remember(&mut made, node, notes.is_ok().then_some((index, object)));
            placed.push((k, last_modelling.filter(|_| notes.is_ok())));
            features.push(Feature {
                name: node.name.clone(),
                kind: Kind::Other(other_kind(class)),
                translated: notes.is_ok(),
                notes: notes.err().into_iter().collect(),
            });
            continue;
        }
        if passive(class) || (class.is_empty() && archive::passive_name(&node.name)) {
            continue;
        }
        remember(&mut made, node, None);
        // A modelling feature not translated yet, or a node whose class
        // was not resolved: the history is not replayed.
        let kind = if class.is_empty() {
            "feature of an unknown type"
        } else {
            other_kind(class)
        };
        placed.push((k, None));
        // A body saved from another part (`moSavedExtBody_c`, an inserted
        // part): the file keeps that part's path, not its body, so a
        // history starting from it has nothing to start from (mitcad#2930:
        // six pipe segments cut from another part's pipe).
        let note = if class == "moSavedExtBody_c" {
            format!(
                "a body of another part (\"{}\"), which the file names but does not keep: the history starts from it and cannot be replayed without that part",
                node.name
            )
        } else if kind.starts_with(['a', 'e', 'i', 'o', 'u']) {
            // (`other feature`, `imported body`: "a other feature" before.)
            format!("an {kind}: not translated yet")
        } else {
            format!("a {kind}: not translated yet")
        };
        features.push(Feature {
            name: node.name.clone(),
            kind: Kind::Other(kind),
            translated: false,
            notes: vec![note],
        });
    }
    // The items of features suppressed in the configuration come in
    // suppressed, with their definitions (the replay keeps a feature
    // suppressed that the file keeps so: no stored face names one).
    for id in &suppressed_ids {
        if let Some(Some(m)) = made.get(id)
            && let Some(item) = usize::try_from(m.index)
                .ok()
                .and_then(|k| timeline.get_mut(k))
        {
            item["isSuppressed"] = json!(true);
        }
    }
    // One not translated is left out (`Design::replayable`).
    for f in &mut features {
        if !f.translated && suppressed_names.contains(&f.name) && !unchanged_names.contains(&f.name)
        {
            f.notes.push(
                "suppressed in the file: left out of the history, its definition not read"
                    .to_owned(),
            );
        }
    }
    let count = timeline.len();
    let dump = json!({
        "schema": "mitcad-f3d-dump",
        "schema_version": 2,
        "generator": {"decoder": "mitcad-sldprt"},
        "units": {"length": "cm", "angle": "rad"},
        "source": {"mode": "sldprt", "file": label},
        "document": {"name": label, "design_type": "ParametricDesignType",
                     "default_length_units": "mm"},
        "timeline": {"available": true, "count": count, "items": timeline},
    });
    Design {
        dump,
        features,
        last_modelling_item: last_modelling,
        base_item,
        suppressed: suppressed_names,
        pictures: nodes
            .iter()
            .filter(|n| n.class.as_deref() == Some("moSketchBitmap_c"))
            .count(),
    }
}

#[cfg(test)]
mod end_condition_tests {
    use super::end_condition;

    /// The declared end condition whose second u32 is 1, up to a face
    /// (type 4), is read; a tagged one so laid out is not (mitcad#2930).
    #[test]
    fn a_declared_end_condition_with_its_second_word_set() {
        let mut d = vec![0u8; 16];
        d.extend_from_slice(&[0xff, 0xff, 1, 0, 11, 0]);
        d.extend_from_slice(b"moEndSpec_c");
        let q = d.len();
        d.extend_from_slice(&[0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0]);
        d.extend_from_slice(&[0; 40]);
        assert_eq!(end_condition(&d, 0, d.len(), None), Some((4, false, q)));
        let mut tagged = vec![0u8; 16];
        tagged.extend_from_slice(&[0x20, 0x82]);
        tagged.extend_from_slice(&d[q..]);
        assert_ne!(
            end_condition(&tagged, 0, tagged.len(), Some(0x8220)).map(|e| e.0),
            Some(4)
        );
    }
}

#[cfg(test)]
mod revolve_type_tests {
    use super::revolve_type;

    fn spec(declared: bool, kind: u8) -> Vec<u8> {
        let mut d = vec![0u8; 20];
        if declared {
            d.extend_from_slice(&[0xff, 0xff, 1, 0, 14, 0]);
            d.extend_from_slice(b"moRevEndSpec_c");
        } else {
            d.extend_from_slice(&[0x52, 0x81]);
        }
        d.extend_from_slice(&[1, 0, 0, 0]);
        d.extend_from_slice(&[0; 8]);
        d.extend_from_slice(&[kind, 0]);
        d.extend_from_slice(&[0; 14]);
        for _ in 0..2 {
            d.extend_from_slice(&0.01f64.to_le_bytes());
        }
        d.extend_from_slice(&[0; 24]);
        d
    }

    /// A revolution's end condition type, declared or by its tag: 6
    /// mid-plane, 0 one direction (mitcad#2930).
    #[test]
    fn a_revolution_s_end_condition_type() {
        for declared in [true, false] {
            let d = spec(declared, 6);
            assert_eq!(revolve_type(&d, 0, d.len()), Some(6));
            let d = spec(declared, 0);
            assert_eq!(revolve_type(&d, 0, d.len()), Some(0));
        }
        assert_eq!(revolve_type(&[0; 80], 0, 80), None);
    }
}

#[cfg(test)]
mod own_body_tests {
    use super::{StoredBody, own_body};

    fn body(features: &[i64]) -> StoredBody {
        StoredBody {
            ids: features.iter().map(|&f| vec![52, f, 1, 0, 1]).collect(),
            ..StoredBody::default()
        }
    }

    /// A boss (id 59) whose faces lie on a stored body of their own beside
    /// the body of the features before it (35, 50) made its own body; one
    /// whose faces lie on their body joined it; without ids, joined.
    #[test]
    fn an_addition_on_a_stored_body_of_its_own() {
        let apart = [body(&[35, 50, 50]), body(&[59, 59])];
        assert!(own_body(59, &[35, 50], &apart));
        let joined = [body(&[35, 50, 59])];
        assert!(!own_body(59, &[35, 50], &joined));
        assert!(!own_body(59, &[35, 50], &[StoredBody::default()]));
    }
}

#[cfg(test)]
mod vertex_tests {
    use super::{sketch_curve_ref, sketch_point_ref};

    /// An end condition up to a sketch's point: the sketch's feature id
    /// (49), a stamp, the point's class tag and number (2), `ff ff ff ff`
    /// and a u32 0. Only a decoded sketch's feature id is taken.
    #[test]
    fn an_end_condition_up_to_a_sketch_point() {
        let mut d: Vec<u8> = vec![0; 20];
        d.extend_from_slice(&49u32.to_le_bytes());
        d.extend_from_slice(&[0x56, 0x2c, 0x55, 0x5d, 0x2d, 0x81, 0x02, 0x00]);
        d.extend_from_slice(&u32::MAX.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        d.extend_from_slice(&9u32.to_le_bytes());
        d.extend_from_slice(&[0; 24]);
        assert_eq!(sketch_point_ref(&d, 0, d.len(), &[12, 49]), Some((49, 2)));
        assert_eq!(sketch_point_ref(&d, 0, d.len(), &[12]), None);
        // A curve reference to a sketch (a split's tool): its feature id
        // (122), a stamp, eight zero bytes and a u32 0x65.
        let mut d: Vec<u8> = vec![0; 12];
        d.extend_from_slice(&122u32.to_le_bytes());
        d.extend_from_slice(&[0x78, 0xd1, 0x98, 0x60]);
        d.extend_from_slice(&[0; 8]);
        d.extend_from_slice(&0x65u32.to_le_bytes());
        d.extend_from_slice(&[0; 24]);
        assert_eq!(sketch_curve_ref(&d, 0, d.len(), &[25, 122]), Some(122));
        assert_eq!(sketch_curve_ref(&d, 0, d.len(), &[25]), None);
    }
}

#[cfg(test)]
mod combine_tests {
    use super::combine_lists;

    /// A thicken's record after its stamp: its lists, then the flag that
    /// it fills the enclosed volume (1), or not (0).
    #[test]
    fn a_thicken_fills_its_volume_or_not() {
        let record = |bodies: &[u16], fills: u32| {
            let mut span: Vec<u8> = vec![0; 12];
            span.extend_from_slice(&1u32.to_le_bytes());
            span.extend_from_slice(&[0x01, 0x00, 0xc9, 0x00]);
            span.extend_from_slice(&1u32.to_le_bytes());
            span.extend_from_slice(&(bodies.len() as u16).to_le_bytes());
            for b in bodies {
                span.extend_from_slice(&b.to_le_bytes());
            }
            span.extend_from_slice(&[0, 0]);
            for v in [1u32, 0x68, 3, fills, 2] {
                span.extend_from_slice(&v.to_le_bytes());
            }
            span.extend_from_slice(&[0; 32]);
            span
        };
        let filled = record(&[0xc7, 0xc6, 0xc8], 1);
        assert_eq!(super::thicken_fills(&filled, 0, filled.len()), Some(true));
        let wall = record(&[0x1bc], 0);
        assert_eq!(super::thicken_fills(&wall, 0, wall.len()), Some(false));
        assert_eq!(super::thicken_fills(&[0; 64], 0, 64), None);
    }

    /// The newer layout (the owner's test set's impeller, eleven bodies
    /// joined into one): after the stamp the operation as a u16 2, a u16,
    /// a u16 0 and a u16 1, then a u32 0 and the eight zero bytes. Its
    /// operation is the u16, not the u32 0 where the older layout keeps it.
    #[test]
    fn a_combine_s_operation_in_the_newer_layout() {
        let mut span: Vec<u8> = vec![0; 16];
        span.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0x1d, 0xa3, 0xd3, 0x01]);
        span.extend_from_slice(&[0xf0, 0x06, 0xbd, 0x92]);
        span.extend_from_slice(&[0x02, 0x00, 0x5d, 0xbb, 0x00, 0x00, 0x01, 0x00]);
        span.extend_from_slice(&0u32.to_le_bytes());
        span.extend_from_slice(&[0; 8]);
        span.extend_from_slice(&1u32.to_le_bytes());
        span.extend_from_slice(&[0x01, 0x00, 0x3c, 0x00]);
        span.extend_from_slice(&1u32.to_le_bytes());
        span.extend_from_slice(&[0x03, 0x00, 0x3b, 0x00, 0x3a, 0x00, 0x39, 0x00]);
        span.extend_from_slice(&[0; 16]);
        assert_eq!(combine_lists(&span, 0, span.len()), Some((Some(2), 3)));
        // The older layout keeps the operation in the u32 that is 0 here.
        span[28..36].fill(0);
        span[36..40].copy_from_slice(&2u32.to_le_bytes());
        assert_eq!(combine_lists(&span, 0, span.len()), Some((Some(2), 3)));
    }
}

#[cfg(test)]
mod fit_tests {
    use super::{Cylinder, Plane, StoredFaces, beside_its_face, by_sketch_wall, fit_on_stored};
    use crate::history::edges::{Arc, BlendEdge, Foot, SketchLine};
    use crate::history::faces::StoredFace;
    use crate::history::sketch::{Curve, Frame, Point, Sketch};

    /// A slot sketch on a bottom face (normal -y): a line 2 mm off its x
    /// axis and a circle of radius 5 mm about (30, 2) mm. The stored body
    /// has the line's wall at z = 2 mm and the hole about (30, 0, 2) mm:
    /// both lie on them in the face's own frame (x along +x, y along +z),
    /// none half a turn about the normal from it.
    #[test]
    fn a_sketch_s_curves_on_the_stored_bodies_in_either_frame() {
        let at = |x: f64, y: f64| Point { x, y };
        let s = Sketch {
            points: vec![
                at(0.01, 0.002),
                at(0.02, 0.002),
                at(0.03, 0.002),
                at(0.035, 0.002),
            ],
            curves: vec![
                Curve::Line { start: 0, end: 1 },
                Curve::Circle { center: 2, seam: 3 },
            ],
            construction: vec![false, false],
            ..Sketch::default()
        };
        let own = Frame {
            rotation: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
            origin: [0.0; 3],
        };
        let turned = Frame {
            rotation: [[-1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]],
            origin: [0.0; 3],
        };
        let stored = StoredFaces {
            planes: vec![Plane {
                origin: [0.0, 0.0, 0.002],
                normal: [0.0, 0.0, 1.0],
            }],
            cylinders: vec![Cylinder {
                origin: [0.03, 0.0, 0.002],
                axis: [0.0, 1.0, 0.0],
                radius: 0.005,
                features: [None; 4],
            }],
            ..StoredFaces::default()
        };
        assert_eq!(fit_on_stored(&s, &own, &stored), 2);
        assert_eq!(fit_on_stored(&s, &turned, &stored), 0);
        // A chamfer as deep as the pocket (1.3 mm, 4.5 mm along its floor)
        // took its wall and its cylinder away: the edges it was made on
        // tell the frames apart, the wall's foot on the floor (1.3 mm in,
        // seen along the normal) where the mouth's reading (4.5 mm off the
        // wall) does not (mitcad#2930).
        let circle = |centre: [f64; 3], radius: f64| Arc {
            centre,
            normal: [0.0, 1.0, 0.0],
            radius,
            mid: [centre[0] - radius, centre[1], centre[2]],
            length: std::f64::consts::TAU * radius,
            direction: [0.0, 0.0, 1.0],
        };
        let edge = |start: [f64; 3], end: [f64; 3], arc, foot| BlendEdge {
            size: 0.0045,
            size2: 0.0013,
            start,
            end,
            axis: None,
            arc,
            features: [None; 4],
            step: None,
            size_on_left: true,
            foot,
            along: None,
        };
        let foot = |start: [f64; 3], end: [f64; 3], arc| {
            Some(Foot {
                start,
                end,
                arc,
                size: 0.0013,
                size2: 0.0045,
            })
        };
        let stored = StoredFaces {
            chamfers: vec![
                edge(
                    [0.005, 0.0, -0.0025],
                    [0.025, 0.0, -0.0025],
                    None,
                    foot([0.025, 0.0013, 0.002], [0.005, 0.0013, 0.002], None),
                ),
                edge(
                    [0.0305, 0.0, 0.002],
                    [0.0305, 0.0, 0.002],
                    Some(circle([0.03, 0.0, 0.002], 0.0005)),
                    foot(
                        [0.035, 0.0013, 0.002],
                        [0.035, 0.0013, 0.002],
                        Some(circle([0.03, 0.0013, 0.002], 0.005)),
                    ),
                ),
            ],
            ..StoredFaces::default()
        };
        assert_eq!(fit_on_stored(&s, &own, &stored), 2);
        assert_eq!(fit_on_stored(&s, &turned, &stored), 0);
    }

    /// A pocket's floor edge chamfered as deep as the pocket, 1.6 mm up
    /// its wall (at z = 23.5 mm) and 4.2 mm along its floor: the stored
    /// strip reads as the mouth on the bottom face 4.2 mm off the wall or
    /// as the wall's foot on the floor (mitcad#2930). The pocket's sketch
    /// line on the bottom face, its wall, lies over the foot (along the
    /// normal): the foot is taken, with its sizes; a sketch over the mouth,
    /// or none, leaves the mouth.
    #[test]
    fn a_chamfer_that_took_its_wall_away_whole_by_the_sketch_s_wall() {
        let edge = BlendEdge {
            size: 0.0042,
            size2: 0.0016,
            start: [-0.2155, 0.0, 0.0193],
            end: [-0.0875, 0.0, 0.0193],
            axis: None,
            arc: None,
            features: [None; 4],
            step: None,
            size_on_left: true,
            foot: Some(Foot {
                start: [-0.0875, 0.0016, 0.0235],
                end: [-0.2155, 0.0016, 0.0235],
                arc: None,
                size: 0.0016,
                size2: 0.0042,
            }),
            along: None,
        };
        let line = |z: f64| SketchLine {
            start: [-0.0875, 0.0, z],
            end: [-0.2155, 0.0, z],
            normal: [0.0, -1.0, 0.0],
        };
        let chosen = by_sketch_wall(&edge, &[line(0.0235)], &[]);
        assert_eq!(chosen.start, [-0.0875, 0.0016, 0.0235]);
        assert_eq!(chosen.end, [-0.2155, 0.0016, 0.0235]);
        assert_eq!((chosen.size, chosen.size2), (0.0016, 0.0042));
        assert!(chosen.foot.is_none());
        assert_eq!(by_sketch_wall(&edge, &[line(0.0193)], &[]), edge);
        assert_eq!(by_sketch_wall(&edge, &[], &[]), edge);
    }

    /// A half disc drawn on a wall (y = 0, x from -60 to -20 mm, 40 mm high)
    /// whose frame is kept with half a turn in its plane: over the wall in
    /// the wall's own frame, past its end with the turn (mitcad#7117). Not
    /// told where a wall lies there too, or where no wall is stored.
    #[test]
    fn a_sketch_beside_its_face_lies_in_the_face_s_own_frame() {
        let at = |x: f64, y: f64| Point { x, y };
        let s = Sketch {
            points: vec![at(-0.043, 0.0), at(-0.037, 0.0), at(-0.04, 0.0)],
            curves: vec![
                Curve::Line { start: 0, end: 1 },
                Curve::Arc {
                    start: 1,
                    end: 0,
                    center: 2,
                },
            ],
            construction: vec![false, false],
            ..Sketch::default()
        };
        let own = Frame {
            rotation: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
            origin: [0.0; 3],
        };
        let turned = Frame {
            rotation: [[-1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]],
            origin: [0.0; 3],
        };
        // (On its foot, z = 0.)
        let wall = |from: f64, to: f64| StoredFace {
            plane: Some(([from, 0.0, 0.0], [0.0, -1.0, 0.0])),
            loops: vec![vec![
                [from, 0.0, 0.0],
                [to, 0.0, 0.0],
                [to, 0.0, 0.04],
                [from, 0.0, 0.04],
            ]],
            ..StoredFace::default()
        };
        let stored = |faces| StoredFaces {
            faces,
            ..StoredFaces::default()
        };
        let one = stored(vec![wall(-0.06, -0.02)]);
        assert!(beside_its_face(&s, &turned, &own, &one));
        assert!(!beside_its_face(&s, &own, &turned, &one));
        let two = stored(vec![wall(-0.06, -0.02), wall(0.02, 0.06)]);
        assert!(!beside_its_face(&s, &turned, &own, &two));
        assert!(!beside_its_face(&s, &turned, &own, &stored(Vec::new())));
        // Partly past the wall's end in its own frame.
        let short = stored(vec![wall(-0.04, -0.02)]);
        assert!(!beside_its_face(&s, &turned, &own, &short));
    }
}

#[cfg(test)]
mod revolve_axis_tests {
    use super::axis_by_stored_faces;
    use crate::history::faces::{Cone, StoredFace};
    use crate::history::sketch::{Curve, Frame, Point, Sketch};

    /// A pin's half section on XZ (sketch x along x, y along z): a 45 x
    /// 17.5 mm rectangle whose bottom line lies on the x axis. The stored
    /// cylinder its revolution (feature 42) made is about the x axis: the
    /// axis is that line (the first curve). A cylinder another feature made
    /// does not count; the revolution's faces about two axes give none.
    #[test]
    fn a_revolution_s_axis_by_the_faces_it_made() {
        let at = |x: f64, y: f64| Point { x, y };
        let s = Sketch {
            points: vec![
                at(0.0, 0.0),
                at(0.045, 0.0),
                at(0.045, 0.0175),
                at(0.0, 0.0175),
            ],
            curves: vec![
                Curve::Line { start: 0, end: 1 },
                Curve::Line { start: 1, end: 2 },
                Curve::Line { start: 2, end: 3 },
                Curve::Line { start: 3, end: 0 },
            ],
            construction: vec![false; 4],
            ..Sketch::default()
        };
        let frame = Frame {
            rotation: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
            origin: [0.0; 3],
        };
        let face = |feature: i64, origin: [f64; 3], axis: [f64; 3]| StoredFace {
            ids: vec![vec![1, feature, 7, 0]],
            cone: Some(Cone {
                origin,
                axis,
                radius: 0.0175,
                half_angle: 0.0,
                material_inside: true,
            }),
            ..StoredFace::default()
        };
        let pin = face(42, [0.01, 0.0, 0.0], [-1.0, 0.0, 0.0]);
        let other = face(43, [0.0, 0.0, 0.01], [0.0, 0.0, 1.0]);
        assert_eq!(
            axis_by_stored_faces(&s, &frame, &[pin.clone(), other.clone()], 42),
            Some(0)
        );
        assert_eq!(
            axis_by_stored_faces(&s, &frame, std::slice::from_ref(&other), 42),
            None
        );
        let skew = face(42, [0.0, 0.0, 0.01], [1.0, 0.0, 0.0]);
        assert_eq!(axis_by_stored_faces(&s, &frame, &[pin, skew], 42), None);
    }
}

#[cfg(test)]
mod text_detail_tests {
    use super::text_detail;
    use crate::history::text::Text;

    /// Two characters, each an outline from its pen to (2, 1) mm off it in
    /// the sketch's axes: along +x from (10, 0) mm the text is at its
    /// first pen along 0 rad, the outline as it is; along -y from (10, 0)
    /// mm it runs along -90°, its outline in that frame (along it -1 mm,
    /// across it 2 mm), so that every point lands where the file has it.
    /// The advance is the pens' distance along the text.
    #[test]
    fn a_text_s_outlines_in_the_frame_its_pens_run_in() {
        let piece = vec![vec![[0.0, 0.0], [0.002, 0.001]]];
        let text = |pens: Vec<[f64; 2]>| Text {
            text: "ab".into(),
            font: Some("Arial".into()),
            height: Some(0.002),
            pens,
            glyphs: vec![vec![piece.clone()], vec![piece.clone()]],
            reading: None,
            mirrored: false,
            edges: Vec::new(),
        };
        let point = |v: &serde_json::Value| -> [f64; 2] {
            let p = &v["glyphs"][0]["contours"][0][0][1];
            [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
        };
        let near =
            |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12;
        let along = text_detail(0, &text(vec![[0.01, 0.0], [0.016, 0.0]]));
        assert_eq!(along["angle"], 0.0);
        assert_eq!(along["penAligned"], true);
        assert_eq!(along["glyphsAsDrawn"], true);
        assert!((along["position"][0].as_f64().unwrap() - 1.0).abs() < 1e-12);
        assert!(near(point(&along), [0.2, 0.1]), "{along}");
        let down = text_detail(0, &text(vec![[0.01, 0.0], [0.01, -0.006]]));
        let angle = down["angle"].as_f64().unwrap();
        assert!(
            (angle + std::f64::consts::FRAC_PI_2).abs() < 1e-12,
            "{angle}"
        );
        assert!(near(point(&down), [-0.1, 0.2]), "{down}");
        let advance = down["glyphs"][0]["advance"].as_f64().unwrap();
        assert!((advance - 0.6).abs() < 1e-12, "{advance}");
        // Mirrored, along -x: reflected along the pens, the point 2 mm on
        // along the text (to -x) and 1 mm up (+y) in the sketch, which in
        // the text's frame (along -x, across -y) is (2, -1) mm.
        let mut back = text(vec![[0.01, 0.0], [0.004, 0.0]]);
        back.mirrored = true;
        let back = text_detail(0, &back);
        let angle = back["angle"].as_f64().unwrap();
        assert!(
            (angle.abs() - std::f64::consts::PI).abs() < 1e-12,
            "{angle}"
        );
        assert!(near(point(&back), [0.2, -0.1]), "{back}");
        // Each of the file's curves one edge: given where a curve gives
        // several pieces (mitcad#2930), not where every one gives one.
        assert!(along["glyphs"][0].get("edges").is_none(), "{along}");
        let mut cut = text(vec![[0.01, 0.0], [0.016, 0.0]]);
        cut.edges = vec![vec![vec![1]], vec![vec![1]]];
        assert!(text_detail(0, &cut)["glyphs"][0].get("edges").is_none());
        cut.edges[1] = vec![vec![1, 2]];
        let detail = text_detail(0, &cut);
        assert!(detail["glyphs"][0].get("edges").is_none(), "{detail}");
        assert_eq!(
            detail["glyphs"][1]["edges"],
            serde_json::json!([[1, 2]]),
            "{detail}"
        );
        // No height in the format, the letter hung below its pen: as high as
        // its curve reaches, not its control point (mitcad#6526).
        let mut hung = text(vec![[0.0, 0.0]]);
        hung.height = None;
        let curve = vec![[0.0, -0.002], [0.003, -0.006], [0.006, -0.002]];
        hung.glyphs = vec![vec![vec![curve]]];
        let height = text_detail(0, &hung)["height"].as_f64().unwrap();
        assert!((height - 0.2).abs() < 1e-12, "{height}");
    }
}

#[cfg(test)]
mod standalone_points_tests {
    use super::standalone_points;
    use crate::history::sketch::{Curve, Point, Sketch};

    /// A hole's placement sketch: two points of their own (one given
    /// twice) and a construction line between two others: the two points.
    #[test]
    fn a_placement_sketch_s_own_points() {
        let p = |x: f64, y: f64| Point { x, y };
        let s = Sketch {
            points: vec![
                p(0.0, 0.0),
                p(0.01, 0.0),
                p(0.02, 0.01),
                p(0.03, 0.02),
                p(0.01, 0.0),
            ],
            curves: vec![Curve::Line { start: 0, end: 3 }],
            construction: vec![true],
            ..Sketch::default()
        };
        let points: Vec<&Point> = standalone_points(&s).collect();
        assert_eq!(points, vec![&p(0.01, 0.0), &p(0.02, 0.01)]);
    }
}

#[cfg(test)]
mod keep_places_tests {
    use super::{Design, Feature, Kind};
    use serde_json::json;

    /// (mitcad#7372) A feature that is not translated gets an item after
    /// the feature before it, saying why; one suppressed gets none, and the
    /// items keep their indices.
    #[test]
    fn untranslated_features_keep_their_places() {
        let feature = |name: &str, kind: Kind, translated: bool, notes: Vec<String>| Feature {
            name: name.to_owned(),
            kind,
            translated,
            notes,
        };
        let why = "its open face is not found".to_owned();
        let shell = || Kind::Other("shell");
        let mut design = Design {
            dump: json!({"timeline": {"items": [
                {"index": 0, "name": "Sketch1", "objectType": "Sketch"},
                {"index": 1, "name": "Boss-Extrude1", "objectType": "ExtrudeFeature"}]}}),
            features: vec![
                feature("Sketch1", Kind::Sketch, true, Vec::new()),
                feature("Shell1", shell(), false, vec![why.clone()]),
                feature("Boss-Extrude1", Kind::Extrude, true, Vec::new()),
                feature("Shell2", shell(), false, Vec::new()),
                feature("Shell3", shell(), false, Vec::new()),
            ],
            last_modelling_item: None,
            base_item: None,
            suppressed: vec!["Shell2".to_owned()],
            pictures: 0,
        };
        design.keep_places();
        let items = design.dump["timeline"]["items"].as_array().unwrap();
        let placed: Vec<_> = items
            .iter()
            .map(|i| {
                (
                    i["name"].as_str().unwrap(),
                    i["index"].as_i64().unwrap(),
                    i["props"]["notTranslated"].as_str(),
                )
            })
            .collect();
        assert_eq!(
            placed,
            [
                ("Sketch1", 0, None),
                ("Shell1", 2, Some(why.as_str())),
                ("Boss-Extrude1", 1, None),
                ("Shell3", 3, Some("shell: not translated yet")),
            ]
        );
    }
}

#[cfg(test)]
mod hole_walls_tests {
    use super::hole_walls;
    use crate::history::faces::{Cone, StoredFace};

    /// A hole (feature 7) of radius 2.5 mm along z at x = 10 mm, its wall
    /// a half cylinder: one wall point, inside the hole (mm). A second
    /// centre with no wall of its own, or a cylinder of the hole across
    /// the direction asked: none.
    #[test]
    fn a_hole_s_walls_where_each_hole_has_one() {
        let wall = |axis: [f64; 3]| StoredFace {
            ids: vec![vec![52, 7, 1, 0, 1]],
            cone: Some(Cone {
                origin: [0.01, 0.0, 0.0],
                axis,
                radius: 0.0025,
                half_angle: 0.0,
                material_inside: false,
            }),
            loops: vec![
                (0..=8)
                    .map(|k| {
                        let a = std::f64::consts::PI * f64::from(k) / 8.0;
                        [0.01 + 0.0025 * a.cos(), 0.0025 * a.sin(), 0.0]
                    })
                    .collect(),
            ],
            ..StoredFace::default()
        };
        let z = [0.0, 0.0, 1.0];
        let faces = vec![wall(z)];
        let walls = hole_walls(&faces, 7, z, &[[0.01, 0.0, -0.005]], 0.0025).unwrap();
        assert_eq!(walls.len(), 1);
        let w = walls[0];
        assert!(((w[0] - 10.0).powi(2) + w[1].powi(2)).sqrt() < 2.5, "{w:?}");
        assert!(hole_walls(&faces, 7, z, &[[0.01, 0.0, 0.0], [0.05, 0.0, 0.0]], 0.0025).is_none());
        let across = vec![wall(z), wall([1.0, 0.0, 0.0])];
        assert!(hole_walls(&across, 7, z, &[[0.01, 0.0, 0.0]], 0.0025).is_none());
    }
}

#[cfg(test)]
mod hole_plane_tests {
    use super::{BTreeSet, only_later_faces_on_plane};
    use crate::history::faces::StoredFace;

    /// A hole on the plane z = -25 mm: the only stored face there is a later
    /// cut's floor, so nothing was there when the hole came; with a face of
    /// an earlier feature, or one without a name, on that plane something
    /// was, and with no face on it nothing is told (mitcad#7117).
    #[test]
    fn a_hole_plane_only_a_later_cut_made() {
        let face = |feature: Option<i64>, z: f64| StoredFace {
            ids: feature.map(|f| vec![1, f, 7]).into_iter().collect(),
            plane: Some(([0.05, 0.1, z], [0.0, 0.0, 1.0])),
            ..StoredFace::default()
        };
        let later = BTreeSet::from([93]);
        let only = |faces: &[StoredFace]| {
            only_later_faces_on_plane(&[[0.0, 0.0, -0.025]], [0.0, 0.0, -1.0], faces, &later)
        };
        let floor = face(Some(93), -0.025);
        let top = face(Some(32), 0.0);
        assert!(only(&[top.clone(), floor.clone()]));
        assert!(!only(&[floor.clone(), face(Some(32), -0.025)]));
        assert!(!only(&[floor, face(None, -0.025)]));
        assert!(!only(&[top]));
        assert!(!only(&[]));
    }
}

#[cfg(test)]
mod revolve_sense_tests {
    use super::revolve_against_normal;
    use crate::history::faces::StoredFace;
    use crate::history::sketch::Frame;

    fn face(feature: i64, z: f64, nz: f64) -> StoredFace {
        StoredFace {
            ids: vec![vec![52, feature, 1, 0, 1]],
            plane: Some(([0.05, 0.1, z], [0.0, 0.0, nz])),
            ..StoredFace::default()
        }
    }

    /// A revolution's start face in its sketch's plane facing along the
    /// normal turned against it, one facing against the normal towards it;
    /// faces of both ways (a half turn), or none, tell nothing; another
    /// feature's face counts only where none of its own is there
    /// (mitcad#5444).
    #[test]
    fn a_revolution_s_sense_by_its_start_face() {
        let frame = Frame {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            origin: [0.0, 0.0, 0.0],
        };
        assert_eq!(
            revolve_against_normal(&frame, &[face(7, 0.0, 1.0)], 7),
            Some(true)
        );
        assert_eq!(
            revolve_against_normal(&frame, &[face(7, 0.0, -1.0)], 7),
            Some(false)
        );
        let half = [face(7, 0.0, 1.0), face(7, 0.0, -1.0)];
        assert_eq!(revolve_against_normal(&frame, &half, 7), None);
        assert_eq!(
            revolve_against_normal(&frame, &[face(7, 0.01, 1.0)], 7),
            None
        );
        let other = [face(9, 0.0, -1.0), face(7, 0.0, 1.0)];
        assert_eq!(revolve_against_normal(&frame, &other, 7), Some(true));
        assert_eq!(
            revolve_against_normal(&frame, &[face(9, 0.0, -1.0)], 7),
            Some(false)
        );
    }
}
