// SPDX-License-Identifier: MIT
//! XT bodies to the neutral B-rep model (`mitcad_asm::brep`, millimetres),
//! which the import builds with OCCT as it builds the other readers'
//! bodies.
//!
//! Topology: a body's regions are solid or void; the faces of a solid
//! body are the faces of its solid regions' shells, each a back-face of
//! its shell (its normal points out of the solid). A face's normal is its
//! surface's natural normal (`du x dv`) when the face's and the surface's
//! senses agree. A loop's fins run with the face on their left; a fin runs
//! along its edge when its sense is `+`; an edge runs from the vertex of
//! its second fin to the vertex of its first, along its curve when the
//! curve's sense is `+`. Edges do not store their parameters: they are
//! the vertices projected on the curve (or the trimmed curve's).
//!
//! Geometry: each surface becomes the neutral kind of the same shape, the
//! file's parameters mapped to the neutral surface's ([`ParamMap`]: the
//! cone's v is its height, OCCT's the slant; a spun surface's angle is
//! OCCT's first parameter); B-splines are clamped (OCCT's form, a
//! periodic one keeps wrapping). Intersection curves are interpolated
//! through their chart's points, curves in a surface's parameters
//! (SP-curves) through points of the surface along them (exactly, as a
//! B-spline, on planes), blends become rolling-ball surfaces that the
//! builder walks (a cliff-edge blend's ball against its edge's curve).
//!
//! Geometry the converter cannot read (foreign geometry, meshes, blends of
//! varying radius) leaves its face or edge on an unknown surface or curve, which
//! the builder leaves out; each is an issue in words.

use std::collections::HashMap;

use mitcad_asm::brep::{
    BSplineCurve, BSplineSurface, BlendSupport, Body, CheckReport, Coedge, Curve, Edge, Face, Lump,
    Shell, Surface, Vertex,
};

use crate::exact::{Exact, Warm};
use crate::geom::{self, Nurbs, add, cross, dot, scale, sub, unit};
use crate::profile;
use crate::read::{NodeRef, XtFile};
use crate::schema::node;

/// Options of the conversion.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Millimetres per model unit: the format's unit is the metre (1000).
    pub scale: f64,
}

impl Default for Options {
    fn default() -> Self {
        Options { scale: 1000.0 }
    }
}

/// The kind of an XT body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyKind {
    Solid,
    Sheet,
    Wire,
    General,
}

impl BodyKind {
    fn of(code: Option<i64>) -> BodyKind {
        match code {
            Some(1) => BodyKind::Solid,
            Some(2) => BodyKind::Wire,
            Some(3) => BodyKind::Sheet,
            _ => BodyKind::General,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            BodyKind::Solid => "solid",
            BodyKind::Sheet => "sheet",
            BodyKind::Wire => "wire",
            BodyKind::General => "general",
        }
    }
}

/// One converted body.
#[derive(Clone, Debug)]
pub struct XtBody {
    /// The BODY node's index.
    pub node: u32,
    pub kind: BodyKind,
    pub body: Body,
    /// The body's colour (sRGB in [0, 1]), when the file stores one.
    pub colour: Option<[f64; 3]>,
    /// Each neutral face's colour, when the file stores one.
    pub face_colours: Vec<Option<[f64; 3]>>,
    /// Each neutral face's id attributes (`FACE_ID_2001`), in their
    /// order: the integers of each one's first integer field; none when
    /// the file stores none. A face keeps the names earlier features gave
    /// it beside a later one's. The `.sldprt` feature history names faces
    /// by these ids (mitcad#2930).
    pub face_ids: Vec<Vec<Vec<i64>>>,
    /// Each neutral face's FACE node (mitcad#6766): where a reader finds
    /// the attributes its own format gives the faces ([`attributes`]).
    pub face_nodes: Vec<u32>,
    /// What could not be read, one line each, in words.
    pub issues: Vec<String>,
    /// Faces on an unknown surface (left out by the builder).
    pub skipped_faces: usize,
    /// Edges on an unknown curve.
    pub unknown_edges: usize,
    /// The box of the body's own geometry (vertices and points along its
    /// edges, mm): what the built body's box is checked against.
    pub geometry_box: Option<([f64; 3], [f64; 3])>,
    pub check: CheckReport,
}

/// How a surface's parameters in the file map to the neutral surface's:
/// `(u', v') = (su u, sv v)`, or `(su v, sv u)` when `swap`; `sign` is
/// the neutral natural normal's direction against the file's (`-1`
/// opposite).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamMap {
    pub swap: bool,
    pub su: f64,
    pub sv: f64,
    pub sign: f64,
}

impl ParamMap {
    const SAME: ParamMap = ParamMap {
        swap: false,
        su: 1.0,
        sv: 1.0,
        sign: 1.0,
    };
}

/// A converted curve: its index in the body and the factor from the
/// file's parameter to the neutral one (`None` where there is no such
/// factor: interpolated intersection curves).
#[derive(Clone, Copy, Debug)]
struct CurveRef {
    index: usize,
    k: Option<f64>,
}

/// The XT colour attributes' names.
/// How far (mm) a stored end point may lie from where the reader puts it:
/// the import's geometric tolerance.
const END_TOLERANCE_MM: f64 = 0.01;
const COLOUR: &str = "SDL/TYSA_COLOUR";
const COLOUR_2: &str = "SDL/TYSA_COLOUR_2";

/// The bodies of the file, each converted: a partition's bodies, or a
/// part's.
pub fn bodies(file: &XtFile, options: &Options) -> Vec<XtBody> {
    file.of_type(node::BODY)
        .map(|b| convert_body(file, b, options))
        .collect()
}

/// The BODY node of an index converted (None when the index is no body's):
/// an assembly's parts one by one (mitcad#5979).
pub fn body(file: &XtFile, index: u32, options: &Options) -> Option<XtBody> {
    let b = file.node(index).filter(|n| n.node_type() == node::BODY)?;
    Some(convert_body(file, b, options))
}

/// The sRGB colour of a node's colour attribute, when it has one.
pub fn colour_of(n: NodeRef<'_>) -> Option<[f64; 3]> {
    let file = n.file;
    let mut at = n.ptr("attributes_groups");
    let mut steps = 0;
    let mut found = None;
    while let Some(i) = at {
        steps += 1;
        if steps > 10_000 {
            break;
        }
        let Some(a) = file.node(i) else { break };
        if a.node_type() == node::ATTRIBUTE {
            let name = a
                .to("definition")
                .and_then(|d| d.to("identifier"))
                .and_then(|id| id.text("string").map(str::to_owned));
            if let Some(name) = name
                && (name == COLOUR || name == COLOUR_2)
            {
                let values: Vec<f64> = a
                    .ptrs("fields")
                    .into_iter()
                    .filter_map(|p| file.node(p))
                    .filter(|v| v.node_type() == node::REAL_VALUES)
                    .flat_map(|v| v.reals("values"))
                    .collect();
                if values.len() >= 3 && values[..3].iter().all(|c| (0.0..=1.0).contains(c)) {
                    let c = [values[0], values[1], values[2]];
                    // The face colour wins over the second (body) one.
                    if name == COLOUR || found.is_none() {
                        found = Some(c);
                    }
                }
            }
        }
        at = a.ptr("next");
    }
    found
}

/// The face id attribute's name.
pub const FACE_ID: &str = "FACE_ID_2001";

/// The integers of the first integer field of each of a node's attributes
/// named `name`, in their order (a node can carry several).
pub fn int_attributes(n: NodeRef<'_>, name: &str) -> Vec<Vec<i64>> {
    let file = n.file;
    let mut at = n.ptr("attributes_groups");
    let mut steps = 0;
    let mut out = Vec::new();
    while let Some(i) = at {
        steps += 1;
        if steps > 10_000 {
            break;
        }
        let Some(a) = file.node(i) else { break };
        if a.node_type() == node::ATTRIBUTE {
            let named = a
                .to("definition")
                .and_then(|d| d.to("identifier"))
                .and_then(|id| id.text("string"))
                == Some(name);
            if named
                && let Some(values) = a
                    .ptrs("fields")
                    .into_iter()
                    .filter_map(|p| file.node(p))
                    .find(|v| v.node_type() == node::INT_VALUES)
            {
                out.push(values.ints("values"));
            }
        }
        at = a.ptr("next");
    }
    out
}

/// One attribute of a node with its values (mitcad#6766): of each kind of
/// value the first field's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attribute {
    /// The name of its definition.
    pub name: String,
    pub ints: Vec<i64>,
    pub reals: Vec<f64>,
    pub text: String,
}

/// The attributes of a node, in their order.
pub fn attributes(n: NodeRef<'_>) -> Vec<Attribute> {
    let file = n.file;
    let mut out = Vec::new();
    for i in chain(file, n.ptr("attributes_groups"), "next") {
        let Some(a) = file.node(i).filter(|a| a.node_type() == node::ATTRIBUTE) else {
            continue;
        };
        let Some(name) = a
            .to("definition")
            .and_then(|d| d.to("identifier"))
            .and_then(|id| id.text("string"))
        else {
            continue;
        };
        let mut attribute = Attribute {
            name: name.to_owned(),
            ..Attribute::default()
        };
        for v in a.ptrs("fields").into_iter().filter_map(|p| file.node(p)) {
            match v.node_type() {
                node::INT_VALUES if attribute.ints.is_empty() => {
                    attribute.ints = v.ints("values");
                }
                node::REAL_VALUES if attribute.reals.is_empty() => {
                    attribute.reals = v.reals("values");
                }
                node::CHAR_VALUES if attribute.text.is_empty() => {
                    attribute.text = v.text("values").unwrap_or_default().to_owned();
                }
                _ => {}
            }
        }
        out.push(attribute);
    }
    out
}

/// Follows a chain of nodes by a pointer field (bounded, stopping at a
/// repeat).
fn chain(file: &XtFile, first: Option<u32>, next: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut at = first;
    while let Some(i) = at {
        if !seen.insert(i) || out.len() > 10_000_000 {
            break;
        }
        out.push(i);
        at = file.node(i).and_then(|n| n.ptr(next));
    }
    out
}

struct Conv<'a> {
    file: &'a XtFile,
    s: f64,
    body: Body,
    vertices: HashMap<u32, usize>,
    edges: HashMap<u32, (usize, bool)>,
    curves: HashMap<u32, CurveRef>,
    surfaces: HashMap<u32, (usize, ParamMap)>,
    /// Blends' spines converted, by node: a blend is converted for each
    /// of its faces and for each blend it supports (mitcad#2929).
    spines: HashMap<u32, Curve>,
    /// Cliff-edge blends' edges converted, by blend and edge node: the same
    /// for each of the blend's faces and each blend it supports, and
    /// exactly refined and continued past its chart (mitcad#4516: three
    /// parts converted them again for each, most of 14 minutes of reading).
    cliff_edges: HashMap<(u32, u32), Curve>,
    /// Blends' supports continued past their ranges, by support node
    /// ([`Conv::continued_support`]; the same for each blend face on the
    /// support, read, continued and converted again for each: mitcad#4693).
    continued_supports: HashMap<u32, Option<Surface>>,
    issues: Vec<String>,
    unknown_edges: usize,
    /// The exact evaluation of what the file defines implicitly
    /// (intersection curves between their chart's points, blends).
    exact: Exact<'a>,
}

/// Every edge of the file converted, with its curve and vertices, in the
/// file's node order: a wire body's curves, which bound no face (the
/// `.sldprt` history keeps a helix's and a composite curve's curves so,
/// mitcad#2930). Edges that cannot be converted are left out and said in
/// the second value.
pub fn edges(file: &XtFile, options: &Options) -> (Body, Vec<String>) {
    let mut c = Conv {
        file,
        s: options.scale,
        body: Body::default(),
        vertices: HashMap::new(),
        edges: HashMap::new(),
        curves: HashMap::new(),
        surfaces: HashMap::new(),
        spines: HashMap::new(),
        cliff_edges: HashMap::new(),
        continued_supports: HashMap::new(),
        issues: Vec::new(),
        unknown_edges: 0,
        exact: Exact::new(file),
    };
    let nodes: Vec<NodeRef<'_>> = file.of_type(node::EDGE).collect();
    for e in nodes {
        if let Err(why) = c.edge(e) {
            c.issue(format!("an edge: {why}"));
        }
    }
    (c.body, c.issues)
}

fn convert_body(file: &XtFile, b: NodeRef<'_>, options: &Options) -> XtBody {
    let _p = profile::scope("body");
    let mut c = Conv {
        file,
        s: options.scale,
        body: Body::default(),
        vertices: HashMap::new(),
        edges: HashMap::new(),
        curves: HashMap::new(),
        surfaces: HashMap::new(),
        spines: HashMap::new(),
        cliff_edges: HashMap::new(),
        continued_supports: HashMap::new(),
        issues: Vec::new(),
        unknown_edges: 0,
        exact: Exact::new(file),
    };
    let kind = BodyKind::of(b.int("body_type"));
    let regions = chain(file, b.ptr("region"), "next");
    let solid: Vec<u32> = regions
        .iter()
        .copied()
        .filter(|&r| file.node(r).and_then(|n| n.char("type")) == Some('S'))
        .collect();
    let chosen = if solid.is_empty() {
        regions.clone()
    } else {
        solid
    };
    let trace = std::env::var_os("MITCAD_IMPORT_TRACE").is_some();
    let body_started = std::time::Instant::now();
    let mut face_index: HashMap<u32, usize> = HashMap::new();
    let mut face_colours = Vec::new();
    let mut face_ids = Vec::new();
    let mut face_nodes = Vec::new();
    let mut skipped_faces = 0;
    for r in chosen {
        let Some(region) = file.node(r) else { continue };
        let mut lump = Lump::default();
        for sh in chain(file, region.ptr("shell"), "next") {
            let Some(shell) = file.node(sh) else { continue };
            let mut faces = chain(file, shell.ptr("face"), "next");
            faces.extend(chain(file, shell.ptr("front_face"), "next_front"));
            let mut out = Shell::default();
            for f in faces {
                if face_index.contains_key(&f) {
                    continue;
                }
                let Some(face) = file.node(f) else { continue };
                let started = std::time::Instant::now();
                let face_scope = profile::scope("face");
                let (converted, skipped) = c.face(face);
                drop(face_scope);
                // A face that takes long (`MITCAD_IMPORT_TRACE`): its node
                // and surface's type.
                if trace && started.elapsed().as_secs_f64() > 1.0 {
                    eprintln!(
                        "xt: face node {f} took {:.2} s (surface type {:?})",
                        started.elapsed().as_secs_f64(),
                        face.to("surface").map(|s| s.node_type())
                    );
                }
                if skipped {
                    skipped_faces += 1;
                }
                let i = c.body.faces.len();
                c.body.faces.push(converted);
                face_colours.push(colour_of(face));
                face_ids.push(int_attributes(face, FACE_ID));
                face_nodes.push(f);
                face_index.insert(f, i);
                out.faces.push(i);
            }
            if !out.faces.is_empty() {
                lump.shells.push(out);
            }
        }
        if !lump.shells.is_empty() {
            c.body.lumps.push(lump);
        }
    }
    if trace {
        eprintln!(
            "xt: body node {}: {} faces in {:.2} s",
            b.index(),
            c.body.faces.len(),
            body_started.elapsed().as_secs_f64()
        );
    }
    let box_scope = profile::scope("box");
    let geometry_box = c.geometry_box();
    drop(box_scope);
    let check_scope = profile::scope("check");
    let check = c.body.check(1e-3);
    drop(check_scope);
    if trace {
        eprintln!(
            "xt: body node {}: box and check, {:.2} s in all",
            b.index(),
            body_started.elapsed().as_secs_f64()
        );
    }
    XtBody {
        node: b.index(),
        kind,
        colour: colour_of(b),
        face_colours,
        face_ids,
        face_nodes,
        issues: c.issues,
        skipped_faces,
        unknown_edges: c.unknown_edges,
        geometry_box,
        check,
        body: c.body,
    }
}

impl Conv<'_> {
    fn issue(&mut self, text: String) {
        if !self.issues.contains(&text) {
            self.issues.push(text);
        }
    }

    fn p(&self, v: [f64; 3]) -> [f64; 3] {
        [v[0] * self.s, v[1] * self.s, v[2] * self.s]
    }

    fn face(&mut self, face: NodeRef<'_>) -> (Face, bool) {
        let file = self.file;
        let surface = face.ptr("surface");
        let (index, map) = match surface.map(|s| self.surface(s, Some(face))) {
            Some(Ok(x)) => x,
            Some(Err(why)) => {
                self.issue(format!("a face's surface: {why}"));
                (self.add_surface(Surface::Unknown(why)), ParamMap::SAME)
            }
            None => {
                self.issue("a face without a surface".into());
                (
                    self.add_surface(Surface::Unknown("no surface".into())),
                    ParamMap::SAME,
                )
            }
        };
        let skipped = matches!(self.body.surfaces[index], Surface::Unknown(_));
        let surface_sense = surface
            .and_then(|s| file.node(s))
            .and_then(|s| s.char("sense"))
            .unwrap_or('+');
        let agree = (face.char("sense").unwrap_or('+') == '+') == (surface_sense == '+');
        let reversed = (if agree { 1.0 } else { -1.0 }) * map.sign < 0.0;
        let mut loops = Vec::new();
        let mut point_loops = Vec::new();
        for l in chain(file, face.ptr("loop"), "next") {
            let Some(lp) = file.node(l) else { continue };
            let fins = chain(file, lp.ptr("fin"), "forward");
            let mut coedges = Vec::new();
            for f in fins {
                let Some(fin) = file.node(f) else { continue };
                match fin.to("edge") {
                    Some(edge) => match self.edge(edge) {
                        Ok((e, along)) => coedges.push(Coedge {
                            edge: e,
                            forward: along == (fin.char("sense").unwrap_or('+') == '+'),
                        }),
                        Err(why) => self.issue(format!("an edge: {why}")),
                    },
                    None => {
                        if let Some(v) = fin.ptr("vertex")
                            && let Some(i) = self.vertex(v)
                        {
                            point_loops.push(i);
                        }
                    }
                }
            }
            if !coedges.is_empty() {
                loops.push(coedges);
            }
        }
        (
            Face {
                surface: index,
                reversed,
                double_sided: false,
                loops,
                point_loops,
            },
            skipped,
        )
    }

    fn add_surface(&mut self, s: Surface) -> usize {
        self.body.surfaces.push(s);
        self.body.surfaces.len() - 1
    }

    fn add_curve(&mut self, c: Curve) -> usize {
        self.body.curves.push(c);
        self.body.curves.len() - 1
    }

    fn vertex(&mut self, v: u32) -> Option<usize> {
        if let Some(&i) = self.vertices.get(&v) {
            return Some(i);
        }
        let n = self.file.node(v)?;
        let point = self.p(n.to("point")?.vector("pvec")?);
        let tolerance = n.real("tolerance").map_or(0.0, |t| t * self.s);
        self.body.vertices.push(Vertex { point, tolerance });
        let i = self.body.vertices.len() - 1;
        self.vertices.insert(v, i);
        Some(i)
    }

    /// The neutral edge of an XT edge and whether it runs along it.
    fn edge(&mut self, edge: NodeRef<'_>) -> Result<(usize, bool), String> {
        if let Some(&e) = self.edges.get(&edge.index()) {
            return Ok(e);
        }
        let _p = profile::scope("edge");
        let file = self.file;
        // Its end vertex is its first (positive) fin's, its start the
        // next fin's.
        let fin = edge.to("fin").ok_or("an edge without fins")?;
        let other = fin.to("other");
        let (mut start, mut end) = (other.and_then(|o| o.ptr("vertex")), fin.ptr("vertex"));
        if fin.char("sense") == Some('-') {
            std::mem::swap(&mut start, &mut end);
        }
        // The curve: the edge's, or (a tolerant edge) a fin's. A fin's
        // curve runs along the fin, which runs with the edge where its sense
        // is the edge's first fin's and against it otherwise (the second fin
        // of an edge between two faces): such a curve runs against the edge
        // whatever its own sense says.
        // Of a tolerant edge's fins, the first with a curve, except that one
        // ending where its B-surface collapses to a point (`ends_at_pole`)
        // goes first: the builder projects the edge's curve on the other
        // faces, and near such a point a curve off the surface by a fraction
        // of a micrometre projects to any parameter along the collapsed side
        // (mitcad#2929: a face 26 µm wide between two such points, whose
        // edges' projections crossed by its tip and healing cut it there).
        let first_sense = fin.char("sense");
        let curve = edge.ptr("curve").map(|c| (c, false)).or_else(|| {
            let mut found = Vec::new();
            let mut at = Some(fin.index());
            let mut seen = 0;
            while let Some(f) = at {
                seen += 1;
                if seen > 64 {
                    break;
                }
                let Some(n) = file.node(f) else { break };
                if let Some(c) = n.ptr("curve") {
                    found.push((c, n.char("sense") != first_sense));
                }
                at = n.ptr("other").filter(|&o| o != fin.index());
            }
            found
                .iter()
                .copied()
                .find(|&(c, _)| found.len() > 1 && ends_at_pole(file, &self.exact.eval, c))
                .or_else(|| found.first().copied())
        });
        let tolerance = edge.real("tolerance").map_or(0.0, |t| t * self.s);
        let Some((curve, against)) = curve else {
            return Err("an edge without a curve".into());
        };
        let cnode = file.node(curve).ok_or("an edge's curve is missing")?;
        let start_v = start.and_then(|v| self.vertex(v));
        let end_v = end.and_then(|v| self.vertex(v));
        let result = match self.edge_geometry(cnode, against, start_v, end_v) {
            Ok(x) => x,
            Err(why) => {
                self.issue(format!("an edge's curve: {why}"));
                self.unknown_edges += 1;
                let c = self.add_curve(Curve::Unknown(why));
                let (a, b) = match (start_v, end_v) {
                    (Some(a), Some(b)) => (a, b),
                    _ => return Err("an edge without vertices on an unknown curve".into()),
                };
                (c, [0.0, 1.0], [a, b], true)
            }
        };
        let (curve_index, t, vertices, along) = result;
        self.body.edges.push(Edge {
            curve: curve_index,
            t,
            vertices,
            tolerance,
        });
        let e = (self.body.edges.len() - 1, along);
        self.edges.insert(edge.index(), e);
        Ok(e)
    }

    /// The neutral curve, parameter range, vertices and direction of an
    /// edge on a curve node between two vertices (none: a ring edge);
    /// `against`: the curve is a fin's that runs against the edge.
    #[allow(clippy::type_complexity)]
    fn edge_geometry(
        &mut self,
        cnode: NodeRef<'_>,
        against: bool,
        start: Option<usize>,
        end: Option<usize>,
    ) -> Result<(usize, [f64; 2], [usize; 2], bool), String> {
        let mut positive = (cnode.char("sense") != Some('-')) != against;
        // A trimmed curve's range is its parameters on its basis.
        let (curve_node, trim) = if cnode.node_type() == node::TRIMMED_CURVE {
            let basis = cnode
                .to("basis_curve")
                .ok_or("a trimmed curve without its basis")?;
            // Its sense is along its basis, which has a sense of its own:
            // an intersection's chart runs the other way when that is `-`
            // (mitcad#2929: every edge of three parts on a trimmed curve
            // of `+` about an intersection of `-` runs against its chart).
            if basis.char("sense") == Some('-') {
                positive = !positive;
            }
            let p1 = cnode
                .real("parm_1")
                .ok_or("a trimmed curve without parameters")?;
            let p2 = cnode
                .real("parm_2")
                .ok_or("a trimmed curve without parameters")?;
            (basis, Some((p1, p2)))
        } else {
            (cnode, None)
        };
        // A closed intersection curve is made for its edge, starting where
        // the edge starts (the neutral edge's first vertex).
        let closed_intersection = curve_node.node_type() == node::INTERSECTION
            && curve_node.to("start").and_then(|l| l.char("type")) == Some('H');
        let first = if positive {
            start.or(end)
        } else {
            end.or(start)
        };
        let cr = match (closed_intersection, first) {
            (true, Some(v)) => {
                let near = self.body.vertices[v].point;
                let curve = self.intersection(curve_node, Some(near), None, 0.0)?;
                CurveRef {
                    index: self.add_curve(curve),
                    k: None,
                }
            }
            _ => self.curve(curve_node)?,
        };
        let curve = self.body.curves[cr.index].clone();
        let (period, start_param) = periodic(&curve);
        let point = |v: usize| self.body.vertices[v].point;
        if let (Some((p1, p2)), Some(k)) = (trim, cr.k) {
            // Along the trim's parameters: the edge runs from point_1 to
            // point_2 when the trimmed curve's sense is `+`.
            let (mut a, mut b) = (k * p1, k * p2);
            // A trim parameter a rounding past its open basis's end (the
            // files store some up to 2e-5 past an SP-curve's range, the
            // builder then refuses the edge's range): its end, where the
            // trimmed curve's stored end point lies on it within the
            // import's tolerance.
            if let (Some((r0, r1)), true) = (curve.range(), period <= 0.0) {
                let ends = [cnode.vector("point_1"), cnode.vector("point_2")];
                for (t, stored) in [&mut a, &mut b].into_iter().zip(ends) {
                    let inside = t.clamp(r0, r1);
                    let on = stored
                        .is_some_and(|p| dist(curve.eval(inside), self.p(p)) <= END_TOLERANCE_MM);
                    if *t != inside && on {
                        *t = inside;
                    }
                }
            }
            let (lo, hi) = (a.min(b), a.max(b));
            let hi = if period > 0.0 && hi <= lo {
                hi + period
            } else {
                hi
            };
            let at_lo = curve.eval(lo);
            let (v0, v1) = match (start, end) {
                (Some(s), Some(e)) => {
                    // The vertex nearer the curve at `lo` is the first.
                    if dist(point(s), at_lo) <= dist(point(e), at_lo) {
                        (s, e)
                    } else {
                        (e, s)
                    }
                }
                _ => {
                    let v = self.add_vertex(at_lo);
                    (v, v)
                }
            };
            // A ring edge (no vertices) runs as the trimmed curve's sense
            // says, its basis's counted (as an untrimmed ring edge does):
            // a ring trimmed once round a circle of sense `-` runs against
            // the circle (mitcad#2929: taken along it, the torus face it
            // bounded in a mirrored body was built the wrong way round).
            let along = match (start, end) {
                (None, None) => positive,
                _ => start.is_none() || Some(v0) == start,
            };
            return Ok((cr.index, [lo, hi], [v0, v1], along));
        }
        match (start, end) {
            (Some(s), Some(e)) => {
                let project = profile::scope("edge.project");
                let (ts, _) = mitcad_asm::convert::project_on_curve(&curve, point(s));
                let (te, _) = mitcad_asm::convert::project_on_curve(&curve, point(e));
                drop(project);
                let along = positive;
                let (mut t0, mut t1, v0, v1) = if along {
                    (ts, te, s, e)
                } else {
                    (te, ts, e, s)
                };
                if period > 0.0 {
                    if s == e || dist(point(s), point(e)) <= 1e-9 * (1.0 + norm(point(s))) {
                        t1 = t0 + period;
                    } else {
                        while t1 <= t0 {
                            t1 += period;
                        }
                        while t1 - t0 > period {
                            t1 -= period;
                        }
                    }
                } else if t1 < t0 {
                    self.issue("an edge runs against its curve's sense".into());
                    std::mem::swap(&mut t0, &mut t1);
                    return Ok((cr.index, [t0, t1], [v1, v0], !along));
                }
                Ok((cr.index, [t0, t1], [v0, v1], along))
            }
            _ => {
                // A ring edge: once round its closed curve, from a vertex
                // made at the curve's start.
                if period <= 0.0 {
                    return Err("a ring edge on an open curve".into());
                }
                let v = self.add_vertex(curve.eval(start_param));
                Ok((
                    cr.index,
                    [start_param, start_param + period],
                    [v, v],
                    positive,
                ))
            }
        }
    }

    fn add_vertex(&mut self, point: [f64; 3]) -> usize {
        self.body.vertices.push(Vertex {
            point,
            tolerance: 0.0,
        });
        self.body.vertices.len() - 1
    }

    /// A curve node as a neutral curve (cached by node).
    fn curve(&mut self, c: NodeRef<'_>) -> Result<CurveRef, String> {
        if let Some(&r) = self.curves.get(&c.index()) {
            return Ok(r);
        }
        let (curve, k) = self.curve_geometry(c)?;
        let index = self.add_curve(curve);
        let r = CurveRef { index, k };
        self.curves.insert(c.index(), r);
        Ok(r)
    }

    fn curve_geometry(&mut self, c: NodeRef<'_>) -> Result<(Curve, Option<f64>), String> {
        let _p = profile::scope(profile::curve_of(c.node_type()));
        let s = self.s;
        // `_what`: the value the data lacks, for the reader of this code.
        let need = |v: Option<[f64; 3]>, _what: &str| {
            v.ok_or_else(|| "a curve whose data is incomplete".to_owned())
        };
        Ok(match c.node_type() {
            node::LINE => (
                Curve::Line {
                    origin: self.p(need(c.vector("pvec"), "point")?),
                    dir: unit(need(c.vector("direction"), "direction")?),
                },
                Some(s),
            ),
            node::CIRCLE | node::ELLIPSE => {
                let (major, minor) = if c.node_type() == node::CIRCLE {
                    let r = c.real("radius").ok_or("a circle without its radius")?;
                    (r, r)
                } else {
                    (
                        c.real("major_radius")
                            .ok_or("an ellipse without its radii")?,
                        c.real("minor_radius")
                            .ok_or("an ellipse without its radii")?,
                    )
                };
                (
                    Curve::Ellipse {
                        center: self.p(need(c.vector("centre"), "centre")?),
                        normal: unit(need(c.vector("normal"), "normal")?),
                        major_dir: unit(need(c.vector("x_axis"), "axis")?),
                        major: major * s,
                        minor: minor * s,
                    },
                    Some(1.0),
                )
            }
            node::B_CURVE => {
                let nurbs = geom::nurbs_curve(c.to("nurbs").ok_or("a B-curve without its data")?)?;
                (Curve::BSpline(self.bspline_curve(&nurbs)?), Some(1.0))
            }
            node::INTERSECTION => (self.intersection(c, None, None, 0.0)?, None),
            node::SP_CURVE => (self.sp_curve(c)?, Some(1.0)),
            node::TRIMMED_CURVE => {
                let basis = c
                    .to("basis_curve")
                    .ok_or("a trimmed curve without its basis")?;
                self.curve_geometry(basis)?
            }
            node::PE_CURVE => return Err("foreign geometry".into()),
            node::POLYLINE => return Err("a polyline".into()),
            _ => return Err("a curve of a kind the reader does not know".into()),
        })
    }

    /// A NURBS curve in 3D (mm), clamped.
    fn bspline_curve(&self, n: &Nurbs) -> Result<BSplineCurve, String> {
        let c = n.clamped();
        let dim = c.poles.first().map_or(0, Vec::len);
        if dim != 4 {
            return Err("a B-curve that is not in 3D".into());
        }
        let (knots, mults) = geom::distinct(&c.knots);
        let curve = BSplineCurve {
            degree: c.degree,
            knots,
            mults,
            poles: c
                .poles
                .iter()
                .map(|p| {
                    [
                        p[0] / p[3] * self.s,
                        p[1] / p[3] * self.s,
                        p[2] / p[3] * self.s,
                    ]
                })
                .collect(),
            weights: c.rational.then(|| c.poles.iter().map(|p| p[3]).collect()),
            periodic: c.periodic,
        };
        if !curve.is_valid() {
            return Err("an invalid B-curve".into());
        }
        Ok(curve)
    }

    /// An intersection curve through its chart's points (and the exact
    /// ends of its terminators), by chord length. A closed one starts at
    /// its chart point nearest `start_near` (mm) when given: an edge from
    /// there runs within the interpolated range, which does not wrap; it
    /// leaves there along `towards` when given (mm or metres: a direction),
    /// else in its chart's order. `extend` (metres, open curves): continued
    /// past the chart's ends that are no terminators that far, where its
    /// surfaces still meet.
    fn intersection(
        &mut self,
        c: NodeRef<'_>,
        start_near: Option<[f64; 3]>,
        towards: Option<[f64; 3]>,
        extend: f64,
    ) -> Result<Curve, String> {
        let _p = profile::scope("intersection");
        let chart = c.to("chart").ok_or("an intersection without its chart")?;
        let mut points: Vec<[f64; 3]> = chart.vectors("hvec");
        if points.len() < 2 {
            return Err("an intersection of fewer than two points".into());
        }
        let terminator = |name: &str| {
            c.to(name)
                .filter(|l| l.char("type") == Some('T'))
                .and_then(|l| l.vectors("hvec").first().copied())
        };
        let terminated = [terminator("start"), terminator("end")];
        if let Some(p) = terminated[0] {
            points.insert(0, p);
        }
        if let Some(p) = terminated[1] {
            points.push(p);
        }
        // A closed curve (a help limit) goes round: its first point again.
        let closed = c.to("start").and_then(|l| l.char("type")) == Some('H');
        // Between the chart's points the curve's exact points, where its
        // surfaces meet, as many as each span's bend needs: the chart is a
        // coarse chordal approximation of the curve ([`crate::exact`]).
        // Where the surfaces cannot be evaluated (blends), the chart's points;
        // a blend's contact line (its boundary surface with a support) gets
        // the ball's contact points.
        if let Some(exact) = self.exact.intersection_points(
            c,
            &points,
            [terminated[0].is_some(), terminated[1].is_some()],
            closed,
        ) {
            points = exact;
        }
        let n = points.len();
        if extend > 0.0 && !closed && n >= 2 {
            let step = extend / 8.0;
            let mut before = if terminated[0].is_none() {
                self.exact
                    .continue_intersection(c, points[0], points[1], step, extend)
            } else {
                Vec::new()
            };
            let after = if terminated[1].is_none() {
                self.exact
                    .continue_intersection(c, points[n - 1], points[n - 2], step, extend)
            } else {
                Vec::new()
            };
            before.reverse();
            before.extend(points);
            before.extend(after);
            points = before;
        }
        if closed {
            if let Some(near) = start_near {
                // In mm from here: the point the edge starts at, on the
                // chart's segment nearest it, becomes the first.
                let mut mm: Vec<[f64; 3]> = points.iter().map(|&p| self.p(p)).collect();
                let n = mm.len();
                let along_segment = |i: usize| {
                    let (a, b) = (mm[i], mm[(i + 1) % n]);
                    let d = sub(b, a);
                    let len2 = dot(d, d);
                    let t = if len2 > 0.0 {
                        (dot(sub(near, a), d) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    dist(add(a, scale(d, t)), near)
                };
                let i = (0..n)
                    .min_by(|&i, &j| along_segment(i).total_cmp(&along_segment(j)))
                    .unwrap_or(0);
                mm.rotate_left((i + 1) % n);
                // Chart points within a thousandth of a millimetre of the
                // start would bend the interpolation there.
                mm.retain(|p| dist(*p, near) > 1e-3);
                mm.insert(0, near);
                mm.push(near);
                if towards.is_some_and(|t| dot(sub(mm[1], near), t) < 0.0) {
                    mm.reverse();
                }
                return closed_curve(mm);
            }
            points.push(points[0]);
            return closed_curve(points.iter().map(|&p| self.p(p)).collect());
        }
        interpolated(points.iter().map(|&p| self.p(p)).collect())
    }

    /// A curve in a surface's parameters: exactly on a plane, else through
    /// points of the surface along it.
    fn sp_curve(&mut self, c: NodeRef<'_>) -> Result<Curve, String> {
        let file = self.file;
        let surface = c.ptr("surface").ok_or("an SP-curve without its surface")?;
        let bcurve = c.to("b_curve").ok_or("an SP-curve without its curve")?;
        let uv = geom::nurbs_curve(bcurve.to("nurbs").ok_or("an SP-curve without its curve")?)?
            .clamped();
        if uv.poles.first().map_or(0, Vec::len) != 3 {
            return Err("an SP-curve whose curve is not in 2D".into());
        }
        let snode = file
            .node(surface)
            .ok_or("an SP-curve's surface is missing")?;
        if snode.node_type() == node::PLANE {
            // The plane maps parameters affinely: the curve's poles mapped.
            let poles: Option<Vec<[f64; 3]>> = uv
                .poles
                .iter()
                .map(|p| {
                    geom::surface_point(file, surface, p[0] / p[2], p[1] / p[2]).map(|q| self.p(q))
                })
                .collect();
            let poles = poles.ok_or("an SP-curve on a plane without its frame")?;
            let (knots, mults) = geom::distinct(&uv.knots);
            let curve = BSplineCurve {
                degree: uv.degree,
                knots,
                mults,
                poles,
                weights: uv.rational.then(|| uv.poles.iter().map(|p| p[2]).collect()),
                periodic: uv.periodic,
            };
            if !curve.is_valid() {
                return Err("an invalid SP-curve".into());
            }
            return Ok(Curve::BSpline(curve));
        }
        let (a, b) = uv.range();
        let mut knots: Vec<f64> = uv
            .knots
            .iter()
            .copied()
            .filter(|t| *t >= a && *t <= b)
            .collect();
        knots.dedup();
        let per_span = 16usize.min(20_000 / knots.len().max(1)).max(2);
        let mut params = Vec::new();
        for w in knots.windows(2) {
            for i in 0..per_span {
                params.push(w[0] + (w[1] - w[0]) * i as f64 / per_span as f64);
            }
        }
        params.push(b);
        let mut points = Vec::with_capacity(params.len());
        // On a blend, its points exactly: the ball's centre on the spine, on
        // the arc between its contacts ([`crate::exact`]).
        let blend = snode.node_type() == node::BLENDED_EDGE;
        let mut warm = Warm::default();
        for &t in &params {
            let q = uv.eval(t);
            let p = if blend {
                self.exact.blend_point(surface, q[0], q[1], &mut warm)
            } else {
                self.exact.eval.surface_point(surface, q[0], q[1])
            };
            let p = p.ok_or(match snode.node_type() {
                node::BLENDED_EDGE => "an SP-curve on a blend the reader cannot evaluate",
                node::SWEPT_SURF => "an SP-curve on a swept surface the reader cannot evaluate",
                node::SPUN_SURF => "an SP-curve on a spun surface the reader cannot evaluate",
                node::OFFSET_SURF => "an SP-curve on an offset surface the reader cannot evaluate",
                _ => "an SP-curve on a surface the reader cannot evaluate",
            })?;
            points.push(self.p(p));
        }
        // More points where the curve between two bends or changes its
        // speed (the surface's own spans, which the parameter curve's knots
        // do not show: a straight parameter line along a surface of hundreds
        // of spans): an interval is halved while its middle lies more than
        // a micrometre off its chord's, so that the curve through the points
        // stays on the surface (mitcad#2929: one through 16 points of such a
        // line strayed millimetres, and healing gave up on its edge).
        let (mut params, mut points) = (params, points);
        for _ in 0..12 {
            let mut more = false;
            let mut ts = Vec::with_capacity(params.len() * 2);
            let mut ps = Vec::with_capacity(points.len() * 2);
            for i in 0..params.len() {
                ts.push(params[i]);
                ps.push(points[i]);
                if i + 1 == params.len() || params.len() + ts.len() - i > MAX_SP_POINTS {
                    continue;
                }
                let t = 0.5 * (params[i] + params[i + 1]);
                let q = uv.eval(t);
                let p = if blend {
                    self.exact.blend_point(surface, q[0], q[1], &mut warm)
                } else {
                    self.exact.eval.surface_point(surface, q[0], q[1])
                };
                let Some(p) = p.map(|p| self.p(p)) else {
                    continue;
                };
                let chord = scale(add(points[i], points[i + 1]), 0.5);
                if dist(p, chord) > 1e-3 {
                    ts.push(t);
                    ps.push(p);
                    more = true;
                }
            }
            params = ts;
            points = ps;
            if !more {
                break;
            }
        }
        Ok(Curve::Interpolated { params, points })
    }

    /// A surface node as a neutral surface (cached by node, except blends,
    /// whose extent comes from the face).
    fn surface(&mut self, s: u32, face: Option<NodeRef<'_>>) -> Result<(usize, ParamMap), String> {
        if let Some(&r) = self.surfaces.get(&s) {
            return Ok(r);
        }
        let n = self.file.node(s).ok_or("a missing surface")?;
        let (surface, map) = self.surface_geometry(n, face)?;
        let index = self.add_surface(surface);
        if n.node_type() != node::BLENDED_EDGE {
            self.surfaces.insert(s, (index, map));
        }
        Ok((index, map))
    }

    fn surface_geometry(
        &mut self,
        n: NodeRef<'_>,
        face: Option<NodeRef<'_>>,
    ) -> Result<(Surface, ParamMap), String> {
        let _p = profile::scope(profile::surface_of(n.node_type()));
        let s = self.s;
        // `_what`: the value the data lacks, for the reader of this code.
        let need = |v: Option<[f64; 3]>, _what: &str| {
            v.ok_or_else(|| "a surface whose data is incomplete".to_owned())
        };
        let real = |v: Option<f64>, _what: &str| {
            v.ok_or_else(|| "a surface whose data is incomplete".to_owned())
        };
        Ok(match n.node_type() {
            node::PLANE => (
                Surface::Plane {
                    origin: self.p(need(n.vector("pvec"), "point")?),
                    normal: unit(need(n.vector("normal"), "normal")?),
                    u_dir: unit(need(n.vector("x_axis"), "axis")?),
                },
                ParamMap {
                    su: s,
                    sv: s,
                    ..ParamMap::SAME
                },
            ),
            node::CYLINDER => (
                Surface::Cone {
                    origin: self.p(need(n.vector("pvec"), "point")?),
                    axis: unit(need(n.vector("axis"), "axis")?),
                    ref_dir: unit(need(n.vector("x_axis"), "axis")?),
                    radius: real(n.real("radius"), "radius")? * s,
                    half_angle: 0.0,
                },
                ParamMap {
                    sv: s,
                    ..ParamMap::SAME
                },
            ),
            node::CONE => {
                // The file's cone widens along its axis, as OCCT's does;
                // its v is the height along the axis, OCCT's the distance
                // along the slant.
                let sin = real(n.real("sin_half_angle"), "angle")?;
                let cos = real(n.real("cos_half_angle"), "angle")?;
                let angle = sin.atan2(cos);
                if !(1e-12..std::f64::consts::FRAC_PI_2 - 1e-12).contains(&angle.abs())
                    || cos <= 0.0
                {
                    return Err("a cone of an invalid angle".into());
                }
                (
                    Surface::Cone {
                        origin: self.p(need(n.vector("pvec"), "point")?),
                        axis: unit(need(n.vector("axis"), "axis")?),
                        ref_dir: unit(need(n.vector("x_axis"), "axis")?),
                        radius: real(n.real("radius"), "radius")? * s,
                        half_angle: angle,
                    },
                    ParamMap {
                        sv: s / cos,
                        ..ParamMap::SAME
                    },
                )
            }
            node::SPHERE => {
                let center = self.p(need(n.vector("centre"), "centre")?);
                let axis = unit(need(n.vector("axis"), "axis")?);
                let ref_dir = unit(need(n.vector("x_axis"), "axis")?);
                let radius = real(n.real("radius"), "radius")? * s;
                let (axis, ref_dir) = face
                    .and_then(|f| self.sphere_frame_off_poles(f, center, axis, radius))
                    .unwrap_or((axis, ref_dir));
                (
                    Surface::Sphere {
                        center,
                        axis,
                        ref_dir,
                        radius,
                    },
                    ParamMap::SAME,
                )
            }
            node::TORUS => {
                let major = real(n.real("major_radius"), "radius")?;
                let minor = real(n.real("minor_radius"), "radius")?;
                if minor <= 0.0 {
                    return Err("a torus without a tube radius".into());
                }
                if major <= 0.0 {
                    // A lemon (a self-intersecting torus, its major radius
                    // negative): the same parametric form, its meridian
                    // circle about the centre moved by the major radius
                    // along the x axis, spun about the axis. The surface of
                    // revolution's angle and meridian parameter are the
                    // torus's u and v, its du x dv theirs (the builder
                    // knows the poles where the meridian meets the axis).
                    let axis = unit(need(n.vector("axis"), "axis")?);
                    let x = unit(need(n.vector("x_axis"), "axis")?);
                    let centre = need(n.vector("centre"), "centre")?;
                    return Ok((
                        Surface::Revolution {
                            curve: Curve::Ellipse {
                                center: self.p(add(centre, scale(x, major))),
                                normal: cross(x, axis),
                                major_dir: x,
                                major: minor * s,
                                minor: minor * s,
                            },
                            origin: self.p(centre),
                            axis,
                        },
                        ParamMap::SAME,
                    ));
                }
                (
                    Surface::Torus {
                        center: self.p(need(n.vector("centre"), "centre")?),
                        axis: unit(need(n.vector("axis"), "axis")?),
                        ref_dir: unit(need(n.vector("x_axis"), "axis")?),
                        major: major * s,
                        minor: minor * s,
                    },
                    ParamMap::SAME,
                )
            }
            node::B_SURFACE => {
                let nurbs =
                    geom::nurbs_surface(n.to("nurbs").ok_or("a B-surface without its data")?)?;
                (
                    Surface::BSpline(self.bspline_surface(&nurbs)?),
                    ParamMap::SAME,
                )
            }
            node::SWEPT_SURF => {
                let section = n
                    .to("section")
                    .ok_or("a swept surface without its section")?;
                let (curve, k) = self.curve_geometry(section)?;
                (
                    Surface::Extrusion {
                        curve,
                        dir: unit(need(n.vector("sweep"), "direction")?),
                    },
                    ParamMap {
                        su: k.unwrap_or(1.0),
                        sv: s,
                        ..ParamMap::SAME
                    },
                )
            }
            node::SPUN_SURF => {
                // A circle or a line spun in a plane of the axis is a
                // sphere, a torus, a cylinder, a cone or a plane: exactly
                // that surface (OCCT's surface of revolution of a whole
                // circle covers its sphere twice).
                if let Some(analytic) = self.spun_analytic(n) {
                    return Ok(analytic);
                }
                let profile = n
                    .to("profile")
                    .ok_or("a spun surface without its profile")?;
                let (curve, k) = self.curve_geometry(profile)?;
                (
                    Surface::Revolution {
                        curve,
                        origin: self.p(need(n.vector("base"), "axis")?),
                        axis: unit(need(n.vector("axis"), "axis")?),
                    },
                    // OCCT's first parameter is the angle.
                    ParamMap {
                        swap: true,
                        su: 1.0,
                        sv: k.unwrap_or(1.0),
                        sign: -1.0,
                    },
                )
            }
            node::OFFSET_SURF => {
                let basis = n
                    .to("surface")
                    .ok_or("an offset surface without its basis")?;
                let (b, map) = self.surface_geometry(basis, face)?;
                let offset = real(n.real("offset"), "offset")?;
                let sense = if basis.char("sense") == Some('-') {
                    -1.0
                } else {
                    1.0
                };
                (
                    Surface::Offset {
                        basis: Box::new(b),
                        distance: offset * s * sense * map.sign,
                    },
                    map,
                )
            }
            node::BLENDED_EDGE => self.blend(n, face)?,
            node::PE_SURF => return Err("foreign geometry".into()),
            node::MESH => return Err("a mesh".into()),
            node::BLEND_BOUND => return Err("a blend's boundary surface".into()),
            _ => return Err("a surface of a kind the reader does not know".into()),
        })
    }

    /// A spun surface that is an analytic surface: a circle in a plane of
    /// the axis spun about it (a sphere when its centre is on the axis, else
    /// a torus), a line parallel to the axis (a cylinder) or in a plane of
    /// it (a cone, or a plane when it is perpendicular to the axis). Its
    /// parameter map's sign is the two natural normals' at a point of the
    /// surface; None when it is none of these or the sign cannot be told.
    fn spun_analytic(&self, n: NodeRef<'_>) -> Option<(Surface, ParamMap)> {
        let profile = n.to("profile")?;
        let base = n.vector("base")?;
        let a = unit(n.vector("axis")?);
        let foot = |p: [f64; 3]| add(base, scale(a, dot(sub(p, base), a)));
        let tol = 1e-9;
        // (surface in metres, its natural unit normal at a point)
        type NormalAt = Box<dyn Fn([f64; 3]) -> [f64; 3]>;
        let (surface, normal_at, samples): (Surface, NormalAt, Vec<f64>) = match profile.node_type()
        {
            node::CIRCLE => {
                let c = profile.vector("centre")?;
                let plane_normal = unit(profile.vector("normal")?);
                let r = profile.real("radius")?;
                let f = foot(c);
                let off = sub(c, f);
                // The circle's plane holds the axis.
                if dot(plane_normal, a).abs() > tol || dot(off, plane_normal).abs() > tol {
                    return None;
                }
                let d = norm(off);
                let samples = vec![0.3, 1.1, 2.0, 4.0, 5.3];
                if d <= tol {
                    (
                        Surface::Sphere {
                            center: f,
                            axis: a,
                            ref_dir: unit(cross(a, plane_normal)),
                            radius: r,
                        },
                        Box::new(move |p| unit(sub(p, f))),
                        samples,
                    )
                } else {
                    let radial = unit(off);
                    (
                        Surface::Torus {
                            center: f,
                            axis: a,
                            ref_dir: radial,
                            major: d,
                            minor: r,
                        },
                        Box::new(move |p| {
                            let q = sub(p, f);
                            let ring = unit(sub(q, scale(a, dot(q, a))));
                            unit(sub(p, add(f, scale(ring, d))))
                        }),
                        samples,
                    )
                }
            }
            node::LINE => {
                let p = profile.vector("pvec")?;
                let dir = unit(profile.vector("direction")?);
                let f = foot(p);
                let rad = sub(p, f);
                let rr = norm(rad);
                let c = cross(dir, a);
                let samples = vec![0.0, 0.001, -0.001, 0.01, -0.01];
                if norm(c) <= tol {
                    if rr <= tol {
                        return None;
                    }
                    let radial = unit(rad);
                    (
                        Surface::Cone {
                            origin: f,
                            axis: a,
                            ref_dir: radial,
                            radius: rr,
                            half_angle: 0.0,
                        },
                        Box::new(move |q| {
                            let w = sub(q, f);
                            unit(sub(w, scale(a, dot(w, a))))
                        }),
                        samples,
                    )
                } else {
                    // In a plane of the axis.
                    if dot(rad, unit(c)).abs() > tol {
                        return None;
                    }
                    let along = dot(dir, a);
                    let outward = unit(sub(dir, scale(a, along)));
                    if along.abs() <= tol {
                        (
                            Surface::Plane {
                                origin: f,
                                normal: a,
                                u_dir: outward,
                            },
                            Box::new(move |_| a),
                            samples,
                        )
                    } else {
                        // The radius grows by the line's run out per its
                        // rise along the axis.
                        let radial = if rr > tol { unit(rad) } else { outward };
                        let half = (dot(dir, radial) / along).atan();
                        let (sin, cos) = half.sin_cos();
                        (
                            Surface::Cone {
                                origin: f,
                                axis: a,
                                ref_dir: radial,
                                radius: rr,
                                half_angle: half,
                            },
                            Box::new(move |q| {
                                let w = sub(q, f);
                                let e = unit(sub(w, scale(a, dot(w, a))));
                                unit(sub(scale(e, cos), scale(a, sin)))
                            }),
                            samples,
                        )
                    }
                }
            }
            _ => return None,
        };
        // The sign: the file's natural normal against the surface's at a
        // point away from the axis.
        let v = 0.7;
        let sign = samples.iter().find_map(|&u| {
            let p = geom::surface_point(self.file, n.index(), u, v)?;
            let xt = geom::surface_normal(self.file, n.index(), u, v)?;
            let d = dot(xt, normal_at(p));
            (d.abs() > 0.5).then_some(d.signum())
        })?;
        let s = self.s;
        let mm = |p: [f64; 3]| scale(p, s);
        let surface = match surface {
            Surface::Sphere {
                center,
                axis,
                ref_dir,
                radius,
            } => Surface::Sphere {
                center: mm(center),
                axis,
                ref_dir,
                radius: radius * s,
            },
            Surface::Torus {
                center,
                axis,
                ref_dir,
                major,
                minor,
            } => Surface::Torus {
                center: mm(center),
                axis,
                ref_dir,
                major: major * s,
                minor: minor * s,
            },
            Surface::Cone {
                origin,
                axis,
                ref_dir,
                radius,
                half_angle,
            } => Surface::Cone {
                origin: mm(origin),
                axis,
                ref_dir,
                radius: radius * s,
                half_angle,
            },
            Surface::Plane {
                origin,
                normal,
                u_dir,
            } => Surface::Plane {
                origin: mm(origin),
                normal,
                u_dir,
            },
            other => other,
        };
        Some((
            surface,
            ParamMap {
                swap: true,
                su: 1.0,
                sv: 1.0,
                sign,
            },
        ))
    }

    /// A NURBS surface in 3D (mm), clamped.
    fn bspline_surface(&self, n: &geom::NurbsSurface) -> Result<BSplineSurface, String> {
        let c = n.clamped();
        if c.poles.first().map_or(0, Vec::len) != 4 {
            return Err("a B-surface that is not in 3D".into());
        }
        let (u_knots, u_mults) = geom::distinct(&c.u_knots);
        let (v_knots, v_mults) = geom::distinct(&c.v_knots);
        if mitcad_asm::brep::product_poles(c.nu, c.nv).is_none() {
            return Err("a B-surface of too many control points".into());
        }
        let surface = BSplineSurface {
            u_degree: c.u_degree,
            v_degree: c.v_degree,
            u_knots,
            u_mults,
            v_knots,
            v_mults,
            nu: c.nu,
            nv: c.nv,
            poles: c
                .poles
                .iter()
                .map(|p| {
                    [
                        p[0] / p[3] * self.s,
                        p[1] / p[3] * self.s,
                        p[2] / p[3] * self.s,
                    ]
                })
                .collect(),
            weights: c.rational.then(|| c.poles.iter().map(|p| p[3]).collect()),
            u_periodic: c.u_periodic,
            v_periodic: c.v_periodic,
            u_closed: c.u_closed && !c.u_periodic,
            v_closed: c.v_closed && !c.v_periodic,
        };
        if !surface.is_valid() {
            return Err("an invalid B-surface".into());
        }
        Ok(surface)
    }

    /// Where a closed cliff edge (an intersection) of the blend `n` should
    /// start (mm) and the way it should run from there: the edge's point
    /// nearest the spine's point 2 µm before its start (on a closed spine
    /// its last chord, else the first chord's continuation), and the
    /// direction to the edge's point nearest the spine's next chart point.
    /// The ball's contact then runs from just past the edge's start to just
    /// before its end over the walk, which stops within 2 µm of the spine's
    /// end (within the import's tolerance). None for an open edge, or where
    /// the points are not found.
    fn edge_seam(&self, n: NodeRef<'_>, edge: NodeRef<'_>) -> Option<([f64; 3], [f64; 3])> {
        let closed = |c: NodeRef<'_>| c.to("start").and_then(|l| l.char("type")) == Some('H');
        if !closed(edge) {
            return None;
        }
        let spine = n
            .to("spine")
            .filter(|s| s.node_type() == node::INTERSECTION)?;
        let chart = spine.to("chart")?.vectors("hvec");
        let (&first, &next) = (chart.first()?, chart.get(1)?);
        let back = if closed(spine) {
            *chart.last()?
        } else {
            sub(scale(first, 2.0), next)
        };
        let step = sub(back, first);
        let length = dot(step, step).sqrt();
        if length <= 0.0 {
            return None;
        }
        let behind = add(first, scale(step, 2e-6 / length));
        let start = self.exact.nearest_on_curve(edge, behind)?;
        let ahead = self.exact.nearest_on_curve(edge, next)?;
        Some((self.p(start), sub(ahead, start)))
    }

    /// A blend's support that the file continues past its ranges (a
    /// B-surface, a swept surface of a B-curve, an offset of one), continued by half its
    /// ranges at each end, exactly as the file continues it
    /// (`geom::NurbsSurface::continued`, `geom::Nurbs::continued`): the
    /// cross-sections through a blend face's end vertices touch the supports
    /// there where another face cuts the blend obliquely (the import lab,
    /// mitcad#2929: by up to 0.1 mm along the spine), and the builder's walk
    /// stops where a support ends. None for other surfaces. Once per support node
    /// ([`Conv::continued_support`] the first time; an error is not kept).
    fn continued_support_once(&mut self, n: NodeRef<'_>) -> Result<Option<Surface>, String> {
        if let Some(s) = self.continued_supports.get(&n.index()) {
            return Ok(s.clone());
        }
        let s = self.continued_support(n)?;
        self.continued_supports.insert(n.index(), s.clone());
        Ok(s)
    }

    /// [`Conv::continued_support_once`], built anew.
    fn continued_support(&self, n: NodeRef<'_>) -> Result<Option<Surface>, String> {
        let _p = profile::scope("support.continued");
        let half = |(a, b): (f64, f64)| 0.5 * (b - a);
        match n.node_type() {
            node::B_SURFACE => {
                let nurbs =
                    geom::nurbs_surface(n.to("nurbs").ok_or("a B-surface without its data")?)?;
                let by = (half(nurbs.u_range()), half(nurbs.v_range()));
                match nurbs.continued(by.0, by.1) {
                    Some(c) => Ok(Some(Surface::BSpline(self.bspline_surface(&c)?))),
                    None => Ok(None),
                }
            }
            node::SWEPT_SURF => {
                let Some(section) = n.to("section").filter(|c| c.node_type() == node::B_CURVE)
                else {
                    return Ok(None);
                };
                let nurbs =
                    geom::nurbs_curve(section.to("nurbs").ok_or("a B-curve without its data")?)?;
                if nurbs.periodic {
                    return Ok(None);
                }
                let curve = nurbs.continued(half(nurbs.range()));
                let dir = n
                    .vector("sweep")
                    .ok_or("a surface whose data is incomplete")?;
                Ok(Some(Surface::Extrusion {
                    curve: Curve::BSpline(self.bspline_curve(&curve)?),
                    dir: unit(dir),
                }))
            }
            // An offset of such a surface: the offset of its basis continued
            // (the file evaluates it so; mitcad#2929: walks between two
            // offsets of B-surfaces stopped where a contact reached a
            // basis's edge, the ball beyond it 0.003-0.005 mm off the
            // surface kept to its range).
            node::OFFSET_SURF => {
                let Some(basis) = n.to("surface") else {
                    return Ok(None);
                };
                let Some(continued) = self.continued_support(basis)? else {
                    return Ok(None);
                };
                let offset = n
                    .real("offset")
                    .ok_or("a surface whose data is incomplete")?;
                let sense = if basis.char("sense") == Some('-') {
                    -1.0
                } else {
                    1.0
                };
                Ok(Some(Surface::Offset {
                    basis: Box::new(continued),
                    distance: offset * self.s * sense,
                }))
            }
            _ => Ok(None),
        }
    }

    /// A rolling-ball blend of constant radius: the ball's centre runs
    /// along the spine touching both supports; the builder walks it over
    /// the spine's range the face needs.
    fn blend(
        &mut self,
        n: NodeRef<'_>,
        face: Option<NodeRef<'_>>,
    ) -> Result<(Surface, ParamMap), String> {
        let cliff_edge = match n.char("blend_type") {
            Some('R') => false,
            Some('E') => true,
            _ => return Err("a blend of a kind the reader does not know".into()),
        };
        let range = n.reals("range");
        let [a, b] = [
            range.first().copied().unwrap_or(0.0),
            range.get(1).copied().unwrap_or(0.0),
        ];
        let supports = n.ptrs("surface");
        if supports.len() != 2 {
            return Err("a blend without its two supports".into());
        }
        // A cliff-edge blend rolls against an edge: that support is a blend
        // of no extent (range [0, 0]) whose spine is the edge's curve.
        let file = self.file;
        let edge_of = |i: usize| {
            file.node(supports[i])
                .filter(|sn| sn.node_type() == node::BLENDED_EDGE)
                .filter(|sn| sn.reals("range").iter().all(|r| *r == 0.0))
                .and_then(|sn| sn.to("spine"))
        };
        let edges = [edge_of(0), edge_of(1)];
        if cliff_edge && edges.iter().all(Option::is_none) {
            return Err("a cliff-edge blend without its edge".into());
        }
        // The radius: the offset of each surface support (an edge's may be
        // stored as nought).
        let offsets: Vec<f64> = [a, b]
            .into_iter()
            .zip(&edges)
            .filter(|(r, e)| e.is_none() || *r != 0.0)
            .map(|(r, _)| r.abs())
            .collect();
        let radius = offsets.first().copied().unwrap_or(0.0);
        if radius == 0.0 || offsets.iter().any(|r| (r - radius).abs() > 1e-9 * radius) {
            return Err("a blend of varying radius".into());
        }
        let mut support = |i: usize| -> Result<BlendSupport, String> {
            if let Some(edge) = edges[i] {
                let key = (n.index(), edge.index());
                if let Some(curve) = self.cliff_edges.get(&key) {
                    return Ok(BlendSupport::Curve(curve.clone()));
                }
                // The ball may roll past the edge's stored extent (its
                // chart): an intersection is continued exactly a few radii.
                let curve = if edge.node_type() == node::INTERSECTION {
                    // A closed edge starts just behind where the ball
                    // touches it at the spine's start, running the way the
                    // contact goes: the builder's walk ends where the
                    // contact meets the curve's ends, which then lie at the
                    // walk's ends (mitcad#2929: the chart's start lay a
                    // quarter of the way round in the corpus's one such
                    // blend).
                    let (near, towards) = self.edge_seam(n, edge).unzip();
                    self.intersection(edge, near, towards, 4.0 * radius)?
                } else {
                    self.curve_geometry(edge)?.0
                };
                self.cliff_edges.insert(key, curve.clone());
                return Ok(BlendSupport::Curve(curve));
            }
            let sn = self
                .file
                .node(supports[i])
                .ok_or("a blend's support is missing")?;
            // A blend's support may be another blend, which the builder
            // makes first: over the extent of its spine this face touches
            // (its vertices on it), not the spine's whole chart, which may
            // run past that blend's own supports.
            let within = (sn.node_type() == node::BLENDED_EDGE)
                .then_some(face)
                .flatten();
            // A B-surface or a swept surface goes on past its ranges as the
            // file continues it: the ball touches it there where the face
            // ends obliquely (another face cutting the blend across).
            if let Some(continued) = self.continued_support_once(sn)? {
                return Ok(BlendSupport::Surface(continued));
            }
            Ok(BlendSupport::Surface(self.surface_geometry(sn, within)?.0))
        };
        let supports = Box::new([support(0)?, support(1)?]);
        let spine_node = n.to("spine").ok_or("a blend without its spine")?;
        let spine = match self.spines.get(&spine_node.index()) {
            Some(spine) => spine.clone(),
            None => {
                let (spine, _) = self.curve_geometry(spine_node)?;
                self.spines.insert(spine_node.index(), spine.clone());
                spine
            }
        };
        // The spine's range the face needs: its vertices projected.
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        if let Some(face) = face {
            let project = profile::scope("blend.project");
            for l in chain(self.file, face.ptr("loop"), "next") {
                let Some(lp) = self.file.node(l) else {
                    continue;
                };
                for f in chain(self.file, lp.ptr("fin"), "forward") {
                    let Some(v) = self.file.node(f).and_then(|f| f.to("vertex")) else {
                        continue;
                    };
                    let Some(p) = v.to("point").and_then(|p| p.vector("pvec")) else {
                        continue;
                    };
                    let (t, _) = mitcad_asm::convert::project_on_curve(&spine, self.p(p));
                    lo = lo.min(t);
                    hi = hi.max(t);
                }
            }
            drop(project);
            // Round a closed spine of no range of its own (a circle, an
            // ellipse), the face's arc may cross the spine's seam, where
            // [lo, hi] is the other arc.
            let (period, _) = periodic(&spine);
            if spine.range().is_none()
                && period > 0.0
                && lo < hi
                && let Some((a, b)) = self.seam_crossing_arc(face, &spine, period)
            {
                lo = a;
                hi = b;
            }
        }
        let found = lo.is_finite() && hi.is_finite() && lo < hi;
        let (period, seam) = periodic(&spine);
        let whole = match spine.range() {
            Some(r) => [r.0, r.1],
            // Once round a closed spine of no range of its own (an ellipse)
            // whose face has no vertices: its whole turn (mitcad#2930: the
            // fillets round two slanted bosses of a public test part, whose
            // body came in without those faces and was no solid).
            None if !found && period > 0.0 => [seam, seam + period],
            None => [lo, hi],
        };
        if !found {
            lo = whole[0];
            hi = whole[1];
        }
        let known = lo.is_finite() && hi.is_finite() && lo < hi;
        if !known {
            return Err("a blend whose extent along its spine is unknown".into());
        }
        // Round a closed spine (a blend round a boss) the whole way, without
        // a margin: the builder closes the surface, whose seam a face may
        // cross, and the spine is not evaluated past its ends. An open one
        // a little past the face's extent.
        let (range, needed) = if period > 0.0 {
            (whole, whole)
        } else {
            // Within a bounded spine's own range (a line has none).
            let margin = 0.02 * (hi - lo);
            let (lo_m, hi_m) = match spine.range() {
                Some((a, b)) => ((lo - margin).max(a), (hi + margin).min(b)),
                None => (lo - margin, hi + margin),
            };
            ([lo_m, hi_m], [lo, hi])
        };
        let positive = spine_node.char("sense") != Some('-');
        Ok((
            Surface::RollingBall {
                supports,
                spine,
                range,
                needed,
                radius: radius * self.s,
                stored: None,
            },
            // Across the section is OCCT's first parameter, along the
            // spine its second. The walked surface's normal is the file's
            // when the spine runs forwards, against it when backwards: so
            // the faces of a part's blends close their solids (the import
            // lab, mitcad#2929: ten bodies with blends of both senses, all
            // valid so and none the other way round).
            ParamMap {
                swap: true,
                su: 1.0,
                sv: 1.0,
                sign: if positive { 1.0 } else { -1.0 },
            },
        ))
    }

    /// Of a face on a closed spine whose parameter runs `period` (a
    /// circle, an ellipse), the arc of the spine the face covers when it
    /// crosses the spine's seam (where its parameter starts again); None
    /// when it does not, or when that is not judged. Judged by points along
    /// all the face's edges (each on a line, a circle or an ellipse of its
    /// own; else not judged): the largest gap between their parameters
    /// round the spine lies outside the face, and when that gap is not the
    /// one across the seam, the face's arc runs from its end on, its
    /// vertices' parameters before it a period on (mitcad#2929: a fillet
    /// over half the rim of an elliptic boss, its vertices at the spine's 0
    /// and half a period, was made over the other half).
    fn seam_crossing_arc(
        &mut self,
        face: NodeRef<'_>,
        spine: &Curve,
        period: f64,
    ) -> Option<(f64, f64)> {
        let _p = profile::scope("blend.seam_arc");
        let file = self.file;
        let (_, start) = periodic(spine);
        let at = |p: [f64; 3]| {
            let (t, _) = mitcad_asm::convert::project_on_curve(spine, p);
            start + (t - start).rem_euclid(period)
        };
        let mut vertices = Vec::new();
        let mut points = Vec::new();
        for l in chain(file, face.ptr("loop"), "next") {
            let lp = file.node(l)?;
            for f in chain(file, lp.ptr("fin"), "forward") {
                let fin = file.node(f)?;
                let p = fin.to("vertex")?.to("point")?.vector("pvec")?;
                vertices.push(at(self.p(p)));
                for q in self.edge_points(fin.to("edge")?, 16)? {
                    points.push(at(q));
                }
            }
        }
        arc_across_seam(&vertices, &points, period)
    }

    /// A frame for the sphere of a face whose boundary comes within a
    /// twentieth of the radius of a pole of the stored frame (where its
    /// parameters are singular): its axis square to the face's mean
    /// direction from the centre, its reference direction the opposite one,
    /// so the face lies about the frame's equator half a turn round, off
    /// its poles and its seam.
    /// Taken where every point of the face's boundary lies within 80° of
    /// that direction, the face alone on its sphere and every edge of it on
    /// a line, a circle or an ellipse of its own (no curve in the sphere's
    /// parameters); else None, the stored frame kept. The sphere is the
    /// same; only its parameters are others (mitcad#2929: a corner patch
    /// whose edge passed 1 µm from a pole and ended 25 µm past it was split
    /// in two by healing).
    fn sphere_frame_off_poles(
        &mut self,
        face: NodeRef<'_>,
        center: [f64; 3],
        axis: [f64; 3],
        radius: f64,
    ) -> Option<([f64; 3], [f64; 3])> {
        if radius.is_nan()
            || radius <= 0.0
            || face.ptr("next_on_surface").is_some()
            || face.ptr("previous_on_surface").is_some()
        {
            return None;
        }
        let file = self.file;
        let mut points = Vec::new();
        for l in chain(file, face.ptr("loop"), "next") {
            let lp = file.node(l)?;
            for f in chain(file, lp.ptr("fin"), "forward") {
                let fin = file.node(f)?;
                points.extend(self.edge_points(fin.to("edge")?, 64)?);
            }
        }
        sphere_frame_for(&points, center, axis, radius)
    }

    /// Points (mm) along an edge on a line, a circle or an ellipse of its
    /// own: `n` + 1, evenly in the curve's parameter from the edge's start
    /// to its end, as the edge's conversion runs it; None for another edge.
    fn edge_points(&mut self, edge: NodeRef<'_>, n: usize) -> Option<Vec<[f64; 3]>> {
        let cnode = edge.to("curve")?;
        if !matches!(cnode.node_type(), node::LINE | node::CIRCLE | node::ELLIPSE) {
            return None;
        }
        let fin = edge.to("fin")?;
        let (mut start, mut end) = (
            fin.to("other").and_then(|o| o.to("vertex")),
            fin.to("vertex"),
        );
        if fin.char("sense") == Some('-') {
            std::mem::swap(&mut start, &mut end);
        }
        let s = self.p(start?.to("point")?.vector("pvec")?);
        let e = self.p(end?.to("point")?.vector("pvec")?);
        let (curve, _) = self.curve_geometry(cnode).ok()?;
        let (period, _) = periodic(&curve);
        let (ts, _) = mitcad_asm::convert::project_on_curve(&curve, s);
        let (te, _) = mitcad_asm::convert::project_on_curve(&curve, e);
        let (t0, mut t1) = if cnode.char("sense") != Some('-') {
            (ts, te)
        } else {
            (te, ts)
        };
        if period > 0.0 {
            if dist(s, e) <= 1e-9 * (1.0 + norm(s)) {
                t1 = t0 + period;
            } else {
                while t1 <= t0 {
                    t1 += period;
                }
                while t1 - t0 > period {
                    t1 -= period;
                }
            }
        }
        Some(
            (0..=n)
                .map(|i| curve.eval(t0 + (t1 - t0) * i as f64 / n as f64))
                .collect(),
        )
    }

    /// The box of the body's vertices and of points along its edges (mm).
    fn geometry_box(&self) -> Option<([f64; 3], [f64; 3])> {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let mut add = |p: [f64; 3]| {
            if p.iter().all(|x| x.is_finite()) {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        };
        for v in &self.body.vertices {
            add(v.point);
        }
        for e in &self.body.edges {
            let c = &self.body.curves[e.curve];
            for i in 0..=16 {
                add(c.eval(e.t[0] + (e.t[1] - e.t[0]) * f64::from(i) / 16.0));
            }
        }
        lo[0].is_finite().then_some((lo, hi))
    }
}

/// A surface node converted alone, for tests of the parameter maps.
#[cfg(test)]
pub(crate) fn surface_for_test(file: &XtFile, index: u32) -> Result<(Surface, ParamMap), String> {
    let mut c = Conv {
        file,
        s: 1000.0,
        body: Body::default(),
        vertices: HashMap::new(),
        edges: HashMap::new(),
        curves: HashMap::new(),
        surfaces: HashMap::new(),
        spines: HashMap::new(),
        cliff_edges: HashMap::new(),
        continued_supports: HashMap::new(),
        issues: Vec::new(),
        unknown_edges: 0,
        exact: Exact::new(file),
    };
    let n = file.node(index).ok_or("no such node")?;
    c.surface_geometry(n, None)
}

/// How near (model units, metres) the points of a side of a B-surface lie
/// to each other where that side collapses to a point: a nanometre.
const POLE: f64 = 1e-9;

/// Whether a fin's curve, an SP-curve (or a trimmed one) on a B-surface,
/// ends at a point where its surface collapses (a side of the surface's
/// parameter domain that is one point: the curve's end and the points of
/// that side at its ends and its middle within [`POLE`] of each other).
fn ends_at_pole(file: &XtFile, eval: &geom::Eval<'_>, curve: u32) -> bool {
    let Some(mut c) = file.node(curve) else {
        return false;
    };
    let mut range = None;
    if c.node_type() == node::TRIMMED_CURVE {
        range = c.real("parm_1").zip(c.real("parm_2"));
        let Some(basis) = c.to("basis_curve") else {
            return false;
        };
        c = basis;
    }
    if c.node_type() != node::SP_CURVE {
        return false;
    }
    let Some(s) = c
        .to("surface")
        .filter(|s| s.node_type() == node::B_SURFACE)
        .and_then(|s| s.to("nurbs"))
        .and_then(|n| eval.nurbs_surface(n))
    else {
        return false;
    };
    let Some(uv) = c
        .to("b_curve")
        .and_then(|b| b.to("nurbs"))
        .and_then(|n| geom::nurbs_curve(n).ok())
        .map(|n| n.clamped())
        .filter(|n| n.poles.first().map_or(0, Vec::len) == 3)
    else {
        return false;
    };
    let (u0, u1) = s.u_range();
    let (v0, v1) = s.v_range();
    let (a, b) = range.unwrap_or_else(|| uv.range());
    [a, b].iter().any(|&t| {
        let q = uv.eval(t);
        let (u, v) = (q[0].clamp(u0, u1), q[1].clamp(v0, v1));
        let p = s.eval(u, v);
        let on = |w: [f64; 3]| dist(w, p) <= POLE;
        let vm = 0.5 * (v0 + v1);
        let um = 0.5 * (u0 + u1);
        (on(s.eval(u, v0)) && on(s.eval(u, vm)) && on(s.eval(u, v1)))
            || (on(s.eval(u0, v)) && on(s.eval(um, v)) && on(s.eval(u1, v)))
    })
}

/// Whether the curve node `index` ends where its surface collapses, for
/// tests of [`ends_at_pole`].
#[cfg(test)]
pub(crate) fn ends_at_pole_for_test(file: &XtFile, index: u32) -> bool {
    ends_at_pole(file, &geom::Eval::new(file), index)
}

/// A curve node converted alone, for tests of the curves' sampling.
#[cfg(test)]
pub(crate) fn curve_for_test(file: &XtFile, index: u32) -> Result<Curve, String> {
    let mut c = Conv {
        file,
        s: 1000.0,
        body: Body::default(),
        vertices: HashMap::new(),
        edges: HashMap::new(),
        curves: HashMap::new(),
        surfaces: HashMap::new(),
        spines: HashMap::new(),
        cliff_edges: HashMap::new(),
        continued_supports: HashMap::new(),
        issues: Vec::new(),
        unknown_edges: 0,
        exact: Exact::new(file),
    };
    let n = file.node(index).ok_or("no such node")?;
    Ok(c.curve_geometry(n)?.0)
}

/// Whether a ring edge (no vertices) on the curve node `index` runs along
/// the curve its conversion makes, for tests of the edges' directions.
#[cfg(test)]
pub(crate) fn ring_edge_along_for_test(file: &XtFile, index: u32) -> Result<bool, String> {
    let mut c = Conv {
        file,
        s: 1000.0,
        body: Body::default(),
        vertices: HashMap::new(),
        edges: HashMap::new(),
        curves: HashMap::new(),
        surfaces: HashMap::new(),
        spines: HashMap::new(),
        cliff_edges: HashMap::new(),
        continued_supports: HashMap::new(),
        issues: Vec::new(),
        unknown_edges: 0,
        exact: Exact::new(file),
    };
    let n = file.node(index).ok_or("no such node")?;
    let (_, _, _, along) = c.edge_geometry(n, false, None, None)?;
    Ok(along)
}

/// The parameter range and the issues of an edge on the curve node `index`
/// between two points (mm), for tests of the edges' ranges.
#[cfg(test)]
pub(crate) fn edge_range_for_test(
    file: &XtFile,
    index: u32,
    start: [f64; 3],
    end: [f64; 3],
) -> Result<([f64; 2], Vec<String>), String> {
    let mut c = Conv {
        file,
        s: 1000.0,
        body: Body::default(),
        vertices: HashMap::new(),
        edges: HashMap::new(),
        curves: HashMap::new(),
        surfaces: HashMap::new(),
        spines: HashMap::new(),
        cliff_edges: HashMap::new(),
        continued_supports: HashMap::new(),
        issues: Vec::new(),
        unknown_edges: 0,
        exact: Exact::new(file),
    };
    let s = c.add_vertex(start);
    let e = c.add_vertex(end);
    let n = file.node(index).ok_or("no such node")?;
    let (_, t, _, _) = c.edge_geometry(n, false, Some(s), Some(e))?;
    Ok((t, c.issues))
}

/// The frame `Conv::sphere_frame_off_poles` gives a sphere from points
/// along its face's boundary (mm): None where none comes within a twentieth
/// of the radius of a pole of the stored frame (`axis`), or where they do
/// not all lie within 80° of their mean direction from the centre.
pub(crate) fn sphere_frame_for(
    points: &[[f64; 3]],
    center: [f64; 3],
    axis: [f64; 3],
    radius: f64,
) -> Option<([f64; 3], [f64; 3])> {
    let poles = [
        add(center, scale(axis, radius)),
        sub(center, scale(axis, radius)),
    ];
    let near_pole = points
        .iter()
        .any(|&p| poles.iter().any(|&q| dist(p, q) <= 0.05 * radius));
    if !near_pole {
        return None;
    }
    let mean = unit(
        points
            .iter()
            .fold([0.0; 3], |m, &p| add(m, unit(sub(p, center)))),
    );
    let within = (80.0_f64).to_radians().cos();
    if norm(mean) < 0.5
        || points
            .iter()
            .any(|&p| dot(unit(sub(p, center)), mean) < within)
    {
        return None;
    }
    // Square to the mean, as near the stored axis's plane as may be.
    let across = cross(mean, axis);
    let new_axis = if norm(across) > 1e-3 {
        unit(across)
    } else {
        unit(cross(
            mean,
            if mean[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            },
        ))
    };
    Some((new_axis, scale(mean, -1.0)))
}

/// Of the parameters round a closed spine (each in its period from the
/// spine's start) of a face's vertices and of points along its edges, the
/// arc the face covers when it crosses the spine's seam: the largest gap
/// between the parameters lies outside the face; when that is not the gap
/// across the seam, the arc runs from the gap's end, the vertices' ends a
/// period on where they lie before it. None when it does not cross the
/// seam (or covers the spine whole).
pub(crate) fn arc_across_seam(vertices: &[f64], points: &[f64], period: f64) -> Option<(f64, f64)> {
    let mut all: Vec<f64> = vertices.iter().chain(points).copied().collect();
    all.sort_by(f64::total_cmp);
    let n = all.len();
    let (largest, gap) = (0..n)
        .map(|i| {
            let next = if i + 1 < n {
                all[i + 1]
            } else {
                all[0] + period
            };
            (i, next - all[i])
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    if largest + 1 == n || gap <= 1e-6 * period {
        return None;
    }
    let from = all[largest + 1];
    let slack = 1e-9 * period;
    let shifted = |t: f64| if t < from - slack { t + period } else { t };
    let lo = vertices
        .iter()
        .map(|&t| shifted(t))
        .fold(f64::INFINITY, f64::min);
    let hi = vertices
        .iter()
        .map(|&t| shifted(t))
        .fold(f64::NEG_INFINITY, f64::max);
    (lo < hi).then_some((lo, hi))
}

/// The period of a closed curve (0 when open) and where its parameter
/// starts.
fn periodic(curve: &Curve) -> (f64, f64) {
    match curve {
        Curve::Ellipse { .. } => (std::f64::consts::TAU, 0.0),
        Curve::BSpline(b) => {
            let (a, e) = b.range();
            let closed = dist(b.eval(a), b.eval(e)) <= 1e-9 * (1.0 + norm(b.eval(a)));
            (if b.periodic || closed { e - a } else { 0.0 }, a)
        }
        Curve::Interpolated { params, points } => {
            let (Some(&a), Some(&e)) = (params.first(), params.last()) else {
                return (0.0, 0.0);
            };
            let closed = points.len() > 2
                && dist(points[0], points[points.len() - 1]) <= 1e-9 * (1.0 + norm(points[0]));
            (if closed { e - a } else { 0.0 }, a)
        }
        _ => (0.0, 0.0),
    }
}

/// A curve interpolated through points by chord length (repeated points
/// dropped).
fn interpolated(points: Vec<[f64; 3]>) -> Result<Curve, String> {
    let mut kept: Vec<[f64; 3]> = Vec::with_capacity(points.len());
    for p in points {
        if kept.last().is_none_or(|q| dist(*q, p) > 1e-9) {
            kept.push(p);
        }
    }
    if kept.len() < 2 {
        return Err("an intersection of fewer than two distinct points".into());
    }
    let mut params = Vec::with_capacity(kept.len());
    let mut t = 0.0;
    for (i, p) in kept.iter().enumerate() {
        if i > 0 {
            t += dist(kept[i - 1], *p);
        }
        params.push(t);
    }
    Ok(Curve::Interpolated {
        params,
        points: kept,
    })
}

/// A closed intersection curve through its points (the first again at the
/// end): one cubic B-spline whose parameter wraps, so that a blend walked
/// along it and the ring edges on it close (as an interpolated curve, which
/// OCCT builds open, they did not).
pub(crate) fn closed_curve(points: Vec<[f64; 3]>) -> Result<Curve, String> {
    // Points within 0.1 µm of the one before add nothing at the import's
    // tolerance and make the interpolation's system all but singular (two
    // of its rows nearly the same).
    let mut kept: Vec<[f64; 3]> = Vec::with_capacity(points.len());
    let n = points.len();
    for (i, p) in points.into_iter().enumerate() {
        let last = i + 1 == n;
        match kept.last_mut() {
            Some(q) if dist(*q, p) <= 1e-4 => {
                // The closing point stays the first again.
                if last {
                    *q = p;
                }
            }
            _ => kept.push(p),
        }
    }
    if kept.len() < 4 {
        return Err("a closed intersection of fewer than four distinct points".into());
    }
    let mut curve = bspline_through(&kept)?;
    curve.periodic = true;
    Ok(Curve::BSpline(curve))
}

/// The most points [`bspline_through`] interpolates (its system is
/// solved whole).
const MAX_INTERPOLATED: usize = 1500;

/// The most points an SP-curve gets where its sampling is refined.
const MAX_SP_POINTS: usize = 4000;

/// The B-spline of degree 3 (less for fewer points) through points at
/// their chord lengths, the knots averaged from the parameters: the global
/// interpolation of Piegl and Tiller's NURBS book (A9.1), clamped.
fn bspline_through(points: &[[f64; 3]]) -> Result<BSplineCurve, String> {
    let n = points.len();
    if n < 2 {
        return Err("a curve through fewer than two points".into());
    }
    if n > MAX_INTERPOLATED {
        return Err("a closed intersection of too many points".into());
    }
    let p = 3.min(n - 1);
    let mut t = Vec::with_capacity(n);
    let mut s = 0.0;
    for (i, q) in points.iter().enumerate() {
        if i > 0 {
            s += dist(points[i - 1], *q);
        }
        t.push(s);
    }
    // The whole knot vector: p + 1 at each end, the averages between.
    let mut knots = vec![t[0]; p + 1];
    for j in 1..n - p {
        knots.push(t[j..j + p].iter().sum::<f64>() / p as f64);
    }
    knots.extend(std::iter::repeat_n(t[n - 1], p + 1));
    // The collocation matrix (row k: the basis functions at t_k) and the
    // points, solved by elimination with partial pivoting.
    let mut a = vec![vec![0.0; n]; n];
    for (k, &tk) in t.iter().enumerate() {
        let mut span = p;
        while span < n - 1 && knots[span + 1] <= tk {
            span += 1;
        }
        for (j, b) in basis(span, tk, p, &knots).into_iter().enumerate() {
            a[k][span - p + j] = b;
        }
    }
    // The matrix is banded: row k is not zero only in columns span - p to
    // span, the spans rising with k and k within its span's p columns, so
    // below the diagonal p rows, above it p columns, 2p with the rows the
    // pivoting swaps. The elimination runs within that band (the rest is
    // zeros, which changed nothing): O(n p²) instead of O(n³), the same
    // poles (mitcad#2929: closed intersections of up to 1500 points, each
    // solved whole, in parts whose reading took most of an hour).
    let below = p;
    let above = 2 * p;
    let mut rhs: Vec<[f64; 3]> = points.to_vec();
    for col in 0..n {
        let last_row = (col + below).min(n - 1);
        let last_col = (col + above).min(n - 1);
        let pivot = (col..=last_row)
            .max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))
            .unwrap_or(col);
        if a[pivot][col].abs() < 1e-14 {
            return Err("a curve whose points cannot be interpolated".into());
        }
        a.swap(col, pivot);
        rhs.swap(col, pivot);
        let (done, rest) = a.split_at_mut(col + 1);
        let pivot_row = &done[col];
        let pivot_rhs = rhs[col];
        for (row, r) in rest.iter_mut().take(last_row - col).enumerate() {
            let f = r[col] / pivot_row[col];
            if f == 0.0 {
                continue;
            }
            for (x, y) in r[col..=last_col].iter_mut().zip(&pivot_row[col..=last_col]) {
                *x -= f * y;
            }
            for (x, y) in rhs[col + 1 + row].iter_mut().zip(pivot_rhs) {
                *x -= f * y;
            }
        }
    }
    let mut poles = vec![[0.0; 3]; n];
    for row in (0..n).rev() {
        let mut v = rhs[row];
        for c in row + 1..=(row + above).min(n - 1) {
            for k in 0..3 {
                v[k] -= a[row][c] * poles[c][k];
            }
        }
        poles[row] = [v[0] / a[row][row], v[1] / a[row][row], v[2] / a[row][row]];
    }
    let (distinct, mults) = geom::distinct(&knots);
    let curve = BSplineCurve {
        degree: p,
        knots: distinct,
        mults,
        poles,
        weights: None,
        periodic: false,
    };
    if !curve.is_valid() {
        return Err("a curve whose points cannot be interpolated".into());
    }
    Ok(curve)
}

/// The p + 1 B-spline basis functions not zero at `t` in `span` (Piegl and
/// Tiller, A2.2).
fn basis(span: usize, t: f64, p: usize, knots: &[f64]) -> Vec<f64> {
    let mut n = vec![0.0; p + 1];
    let mut left = vec![0.0; p + 1];
    let mut right = vec![0.0; p + 1];
    n[0] = 1.0;
    for j in 1..=p {
        left[j] = t - knots[span + 1 - j];
        right[j] = knots[span + j] - t;
        let mut saved = 0.0;
        for r in 0..j {
            let denom = right[r + 1] + left[j - r];
            let temp = if denom == 0.0 { 0.0 } else { n[r] / denom };
            n[r] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        n[j] = saved;
    }
    n
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn norm(a: [f64; 3]) -> f64 {
    dist(a, [0.0; 3])
}
