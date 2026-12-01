// SPDX-License-Identifier: MIT
//! A printed circuit board's design built from its `.kicad_pcb` file
//! (mitcad#2648), read by `mitcad-pcb`: the design a linked board shows
//! (`board_link.rs`), as a linked design file would be.
//!
//! - The root holds the board: a sketch of its outline (the outline
//!   layer's curves joined into loops, a cutout a loop inside another)
//!   extruded by the board's thickness from z 0 up; the holes chosen, each
//!   group of holes that do not overlap one sketch of circles and slots cut
//!   through it; with the options, the outer copper and the silkscreen as
//!   thin bodies on its faces (the kernel's extrusion of their outlines).
//! - Each footprint that is a part of the board's bill of materials is a
//!   component named by its reference, placed where the footprint is: on
//!   the top at the board's top face, on the bottom turned over about the
//!   x axis at its bottom face, turned by the footprint's rotation. Its
//!   bodies are its 3D models read from their files, placed by their
//!   offsets, rotations and scales; a footprint without a model that can
//!   be read has a box of its courtyard ([`BOX_HEIGHT`] high), and a line
//!   says why. Its reference, value, footprint and properties are the
//!   component's properties (set `Board`, source `pcb`), and the parts
//!   list's Description and Part number (set `Identity`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{BodyAttributes, DocState};
use crate::assembly::{BoardHoles, BoardLink};
use crate::exchange::ReadOptions;
use crate::features::{BaseBody, BaseDef, Brep, FeatureDef, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::{ExtrudeSpec, Kernel};
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
use crate::properties::{BaseType, Property, PropertyOwner, PropertyValue, Source};
use crate::transform::Transform;
use crate::{EntityUid, RegionKey, SegmentKey};
use mitcad_pcb::{Area, Board, Footprint, HoleChoice, Loop, ModelFile, Seg};

/// The height of the box that stands for a footprint without a model (mm).
pub(crate) const BOX_HEIGHT: f64 = 1.0;

/// The thickness of the copper bodies (mm): one ounce of copper.
pub(crate) const COPPER_THICKNESS: f64 = 0.035;

/// The thickness of the silkscreen bodies (mm), above the copper.
pub(crate) const SILKSCREEN_THICKNESS: f64 = 0.01;

/// The set of the footprints' properties on their components.
pub(crate) const BOARD_SET: &str = "Board";

/// A board's design and what it is made of.
pub(crate) struct BoardDesign {
    pub state: DocState,
    /// Holes drilled.
    pub holes: usize,
    /// Footprints made components, and of them those a box stands for.
    pub parts: usize,
    pub boxes: usize,
    /// What did not come in as the file has it, one line each.
    pub messages: Vec<String>,
}

fn choice(holes: BoardHoles) -> HoleChoice {
    match holes {
        BoardHoles::All => HoleChoice::All,
        BoardHoles::Mounting => HoleChoice::Mounting,
        BoardHoles::None => HoleChoice::None,
    }
}

/// The model files a board's footprints use that the import reads, as
/// found from the board's folder `dir` (for the link's digest).
pub(crate) fn board_models(board: &Board, dir: &Path) -> Vec<PathBuf> {
    let env = |name: &str| std::env::var(name).ok();
    let exists = |p: &Path| p.is_file();
    let mut out = Vec::new();
    for f in board.footprints.iter().filter(|f| f.is_part()) {
        for m in f.models.iter().filter(|m| !m.hidden) {
            if let ModelFile::Found(p) = mitcad_pcb::find_model(&m.path, dir, &env, &exists)
                && !out.contains(&p)
            {
                out.push(p);
            }
        }
    }
    out
}

/// Where a board's 3D models may be read from: anywhere, or only inside
/// some folders (an agent's connection, mitcad#2648).
#[derive(Clone, Copy)]
pub(crate) struct ModelReach<'a> {
    pub env: &'a dyn Fn(&str) -> Option<String>,
    /// None: anywhere; else only inside these folders.
    pub folders: Option<&'a [PathBuf]>,
}

impl ModelReach<'_> {
    fn allows(&self, path: &Path) -> bool {
        let Some(folders) = self.folders else {
            return true;
        };
        let Ok(path) = path.canonicalize() else {
            return false;
        };
        folders
            .iter()
            .filter_map(|f| f.canonicalize().ok())
            .any(|f| path.starts_with(f))
    }
}

/// The board's design from its file's text; `file` is where it was read
/// (its folder is `${KIPRJMOD}`), `reach` the environment's variables and
/// where its models may be read.
pub(crate) fn board_design<K: Kernel>(
    kernel: &K,
    text: &str,
    file: &Path,
    options: &BoardLink,
    reach: ModelReach<'_>,
) -> Result<BoardDesign, String> {
    let env = reach.env;
    let board = mitcad_pcb::parse_board(text)?;
    let dir = file.parent().unwrap_or(Path::new("."));
    let (areas, open) = mitcad_pcb::outline_areas(&board);
    if areas.is_empty() {
        return Err(
            "the board has no closed outline: its outline layer (Edge.Cuts) has no curves that \
             close"
                .to_owned(),
        );
    }
    let mut b = Builder {
        state: DocState::default(),
        messages: Vec::new(),
    };
    if open > 0 {
        b.messages.push(format!(
            "curves of the board's outline that close no loop are left out: {open}"
        ));
    }
    let root = ComponentUid::ROOT;
    // The board.
    let mut sketch = Sketch::default();
    let mut regions = Vec::new();
    for area in &areas {
        let outer = sketch.add_loop(&area.outer);
        for hole in &area.holes {
            sketch.add_loop(hole);
        }
        regions.extend(loop_key(&outer));
    }
    let outline = b.add(sketch.def(), "Board outline", root)?;
    let profiles: Vec<Value> = regions
        .iter()
        .map(|r| json!({"sketch": outline.to_string(), "region": r}))
        .collect();
    let board_feature = b.add(
        json!({"type": "extrude", "profiles": profiles,
               "extent": {"type": "distance", "distance": board.thickness},
               "operation": "new_body"}),
        "Board",
        root,
    )?;
    b.look(BodyUid::new(board_feature, 0), "paint_green");
    // Copper and silkscreen, on the board's faces.
    let t = board.thickness;
    if options.copper {
        for (top, name) in [(true, "Copper top"), (false, "Copper bottom")] {
            let areas = mitcad_pcb::copper(&board, top);
            let (z0, z1) = if top {
                (t, t + COPPER_THICKNESS)
            } else {
                (-COPPER_THICKNESS, 0.0)
            };
            b.thin_body(kernel, &areas, z0, z1, name, "copper")?;
        }
    }
    if options.silkscreen {
        for (top, name) in [(true, "Silkscreen top"), (false, "Silkscreen bottom")] {
            let areas = mitcad_pcb::silkscreen(&board, top);
            let (z0, z1) = if top {
                (
                    t + COPPER_THICKNESS,
                    t + COPPER_THICKNESS + SILKSCREEN_THICKNESS,
                )
            } else {
                (-COPPER_THICKNESS - SILKSCREEN_THICKNESS, -COPPER_THICKNESS)
            };
            b.thin_body(kernel, &areas, z0, z1, name, "paint_white")?;
        }
        let texts = board.silk_texts[0] + board.silk_texts[1];
        if texts > 0 {
            b.messages.push(format!(
                "texts of the silkscreen are not drawn, so they are left out: {texts}"
            ));
        }
    }
    // The holes, through the board and the thin bodies.
    let holes = mitcad_pcb::holes(&board, choice(options.holes));
    for (i, group) in mitcad_pcb::separate_holes(&holes).iter().enumerate() {
        let mut sketch = Sketch::default();
        let mut keys = Vec::new();
        for hole in group {
            let area = hole.area();
            let curves = sketch.add_loop(&area.outer);
            keys.extend(loop_key(&curves));
        }
        let (sketch_name, cut_name) = if i == 0 {
            ("Holes".to_owned(), "Drill".to_owned())
        } else {
            (format!("Holes {}", i + 1), format!("Drill {}", i + 1))
        };
        let s = b.add(sketch.def(), &sketch_name, root)?;
        let profiles: Vec<Value> = keys
            .iter()
            .map(|r| json!({"sketch": s.to_string(), "region": r}))
            .collect();
        b.add(
            json!({"type": "extrude", "profiles": profiles,
                   "extent": {"type": "through_all", "both_sides": true},
                   "operation": "cut"}),
            &cut_name,
            root,
        )?;
    }
    // The footprints.
    let exists = |p: &Path| p.is_file();
    let mut read: BTreeMap<PathBuf, Option<Vec<crate::exchange::ImportBody<K::Shape>>>> =
        BTreeMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut parts = 0;
    let mut boxes = 0;
    for f in board.footprints.iter().filter(|f| f.is_part()) {
        parts += 1;
        let name = unique_name(f, &mut names);
        let component = b.state.assembly.create(Some(&name), None);
        b.state
            .assembly
            .place(component, root, placement(f, board.thickness));
        b.properties(component, f);
        let mut bodies = Vec::new();
        let mut why = None;
        for m in f.models.iter().filter(|m| !m.hidden) {
            match mitcad_pcb::find_model(&m.path, dir, env, &exists) {
                ModelFile::Found(path) if !reach.allows(&path) => {
                    why.get_or_insert(
                        "its 3D model is outside the folders this connection may read",
                    );
                }
                ModelFile::Found(path) => {
                    let shapes = read.entry(path.clone()).or_insert_with(|| {
                        kernel
                            .read_file(&path.to_string_lossy(), &ReadOptions::default())
                            .ok()
                            .filter(|b| !b.is_empty())
                    });
                    let Some(shapes) = shapes else {
                        why.get_or_insert("its 3D model's file cannot be read");
                        continue;
                    };
                    let place = model_transform(m);
                    for body in shapes.iter() {
                        let shape = if place.is_identity() {
                            body.shape.clone()
                        } else {
                            kernel
                                .transform_shape(&body.shape, &place, None)
                                .map_err(|e| e.to_string())?
                        };
                        let data = kernel.brep_data(&shape).map_err(|e| e.to_string())?;
                        let mesh = kernel
                            .body_kind(&shape)
                            .is_ok_and(|k| k == crate::exchange::BodyKind::Mesh);
                        bodies.push(BaseBody {
                            name: body.name.clone().filter(|n| !n.trim().is_empty()),
                            color: body.color,
                            mesh,
                            brep: Brep::new(data),
                            number: None,
                            first_face: None,
                            cage: None,
                            material: None,
                            appearance: None,
                            face_appearances: BTreeMap::new(),
                        });
                    }
                }
                ModelFile::Vrml(_) => {
                    why.get_or_insert(
                        "its 3D model is a VRML file, which has no solids to read, and there is \
                         no STEP file beside it",
                    );
                }
                ModelFile::Unsupported(_) => {
                    why.get_or_insert("its 3D model is a file of a kind that is not read");
                }
                ModelFile::Missing => {
                    why.get_or_insert("its 3D model's file is not found");
                }
                ModelFile::Unset(_) => {
                    why.get_or_insert(
                        "its 3D model's path uses a variable that is not set on this computer",
                    );
                }
            }
        }
        if !bodies.is_empty() {
            b.add_def(
                &FeatureDef::Base(BaseDef::new(bodies)),
                &format!("{name} model"),
                component,
            )?;
            continue;
        }
        let why = why.unwrap_or("it has no 3D model");
        match f.footprint_box() {
            Some(extent) => {
                boxes += 1;
                b.footprint_box(component, &name, extent)?;
                b.messages.push(format!(
                    "{name}: {why}, so a box of its courtyard stands for it"
                ));
            }
            None => b.messages.push(format!(
                "{name}: {why}, and it has no courtyard or pads to make a box of, so it has no body"
            )),
        }
    }
    Ok(BoardDesign {
        state: b.state,
        holes: holes.len(),
        parts,
        boxes,
        messages: b.messages,
    })
}

/// A component's name: the footprint's reference, else its footprint's
/// name; made unique among `names`.
fn unique_name(f: &Footprint, names: &mut Vec<String>) -> String {
    let base = if f.reference.trim().is_empty() || f.reference.contains('?') {
        f.name().to_owned()
    } else {
        f.reference.trim().to_owned()
    };
    let base = if base.is_empty() {
        "Footprint".to_owned()
    } else {
        base
    };
    let mut name = base.clone();
    let mut n = 2;
    while names.iter().any(|x| x.eq_ignore_ascii_case(&name)) {
        name = format!("{base} ({n})");
        n += 1;
    }
    names.push(name.clone());
    name
}

/// Where a footprint's component is placed: at its place on the board's
/// top face, or turned over about the x axis at the bottom face, turned
/// by its rotation about z.
pub(crate) fn placement(f: &Footprint, thickness: f64) -> Transform {
    let z = if f.bottom { 0.0 } else { thickness };
    let at = Transform::translation([f.position[0], f.position[1], z]);
    let turn = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], f.angle.to_radians())
        .expect("a non-zero axis");
    let placed = at.after(&turn);
    if f.bottom {
        let over = Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], std::f64::consts::PI)
            .expect("a non-zero axis");
        placed.after(&over)
    } else {
        placed
    }
}

/// A 3D model's place in its footprint: scaled, turned by the negatives
/// of its rotations (x first, then y, then z), moved by its offset.
pub(crate) fn model_transform(m: &mitcad_pcb::Model3d) -> Transform {
    let axis = |k: usize| {
        let mut a = [0.0; 3];
        a[k] = 1.0;
        a
    };
    let turn = |k: usize| {
        Transform::rotation([0.0; 3], axis(k), -m.rotate[k].to_radians()).expect("an axis")
    };
    let scale = if m.scale == [1.0; 3] {
        Transform::IDENTITY
    } else {
        Transform::scale([0.0; 3], m.scale)
    };
    Transform::translation(m.offset)
        .after(&turn(2))
        .after(&turn(1))
        .after(&turn(0))
        .after(&scale)
}

struct Builder {
    state: DocState,
    messages: Vec<String>,
}

impl Builder {
    fn add(
        &mut self,
        def: Value,
        name: &str,
        component: ComponentUid,
    ) -> Result<FeatureUid, String> {
        let def: FeatureDef<ValueInput> =
            serde_json::from_value(def).map_err(|e| format!("the board's {name}: {e}"))?;
        self.add_def(&def, name, component)
    }

    fn add_def(
        &mut self,
        def: &FeatureDef<ValueInput>,
        name: &str,
        component: ComponentUid,
    ) -> Result<FeatureUid, String> {
        // A name taken (two components of one reference) gets a number.
        let mut wanted = name.to_owned();
        let mut n = 2;
        while self.state.check_feature_name(&wanted).is_err() {
            wanted = format!("{name} ({n})");
            n += 1;
        }
        self.state
            .add_feature_in(def, Some(&wanted), component)
            .map(|added| added.uid)
            .map_err(|e| e.to_string())
    }

    /// A body takes a library appearance.
    fn look(&mut self, body: BodyUid, appearance: &str) {
        self.state.body_attributes.insert(
            body,
            BodyAttributes {
                appearance: Some(appearance.to_owned()),
                ..BodyAttributes::default()
            },
        );
    }

    /// Thin outlines between the heights `z0` and `z1` as one base body
    /// (none when there are no outlines).
    fn thin_body<K: Kernel>(
        &mut self,
        kernel: &K,
        areas: &[Area],
        z0: f64,
        z1: f64,
        name: &str,
        appearance: &str,
    ) -> Result<(), String> {
        if areas.is_empty() {
            return Ok(());
        }
        let mut next = 1u32;
        let regions: Vec<ProfileRegion> =
            areas.iter().filter_map(|a| region(a, &mut next)).collect();
        let shape = kernel
            .extrude(&ExtrudeSpec {
                feature: FeatureUid(0),
                frame: SketchFrame::XY,
                regions: &regions,
                direction: [0.0, 0.0, 1.0],
                start: z0,
                end: z1,
            })
            .map_err(|e| format!("the board's {}: {e}", name.to_lowercase()))?;
        let data = kernel.brep_data(&shape).map_err(|e| e.to_string())?;
        let body = BaseBody {
            name: Some(name.to_owned()),
            color: None,
            mesh: false,
            brep: Brep::new(data),
            number: None,
            first_face: None,
            cage: None,
            material: None,
            appearance: None,
            face_appearances: BTreeMap::new(),
        };
        let uid = self.add_def(
            &FeatureDef::Base(BaseDef::new(vec![body])),
            name,
            ComponentUid::ROOT,
        )?;
        self.look(BodyUid::new(uid, 0), appearance);
        Ok(())
    }

    /// A box of a footprint's courtyard in its component.
    fn footprint_box(
        &mut self,
        component: ComponentUid,
        name: &str,
        [lo, hi]: [[f64; 2]; 2],
    ) -> Result<(), String> {
        let mut sketch = Sketch::default();
        let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
        let curves = sketch.add_loop(&Loop::polygon(&corners));
        let key = loop_key(&curves).ok_or("an empty box")?;
        let s = self.add(sketch.def(), &format!("{name} courtyard"), component)?;
        self.add(
            json!({"type": "extrude",
                   "profiles": [{"sketch": s.to_string(), "region": key}],
                   "extent": {"type": "distance", "distance": BOX_HEIGHT},
                   "operation": "new_body"}),
            &format!("{name} box"),
            component,
        )?;
        Ok(())
    }

    /// A footprint's properties on its component.
    fn properties(&mut self, component: ComponentUid, f: &Footprint) {
        let owner = PropertyOwner::Component(component);
        let store = &mut self.state.properties;
        let mut text = |set: &str, key: &str, value: &str| {
            if !value.trim().is_empty() {
                store.put(
                    owner,
                    set,
                    Property::new(
                        key,
                        BaseType::Text,
                        PropertyValue::Text(value.trim().to_owned()),
                        Source::Pcb,
                    ),
                );
            }
        };
        text(BOARD_SET, "Reference", &f.reference);
        text(BOARD_SET, "Value", &f.value);
        text(BOARD_SET, "Footprint", &f.lib_id);
        text(BOARD_SET, "Side", if f.bottom { "bottom" } else { "top" });
        let mut description = None;
        let mut part_number = None;
        for (key, value) in &f.properties {
            // The footprint's name is written above from its library id.
            if key.eq_ignore_ascii_case("Footprint") {
                continue;
            }
            // A key may not hold the set separator.
            let key = key.replace('/', "\u{2215}");
            text(BOARD_SET, &key, value);
            let lower = key.to_ascii_lowercase();
            if lower == "description" {
                description = Some(value.clone());
            }
            if matches!(
                lower.as_str(),
                "mpn"
                    | "manufacturer part number"
                    | "manufacturer_part_number"
                    | "part number"
                    | "partnumber"
            ) {
                part_number = Some(value.clone());
            }
        }
        // What the parts list's Description and Part number columns read.
        let description = description.unwrap_or_else(|| {
            [f.value.trim(), f.name()]
                .iter()
                .filter(|s| !s.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" ")
        });
        text("Identity", "Description", &description);
        if let Some(number) = part_number {
            text("Identity", "Part number", &number);
        }
    }
}

/// A sketch's entities as they are added.
#[derive(Default)]
struct Sketch {
    entities: Vec<Value>,
    next: u32,
}

impl Sketch {
    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    fn point(&mut self, at: [f64; 2]) -> u32 {
        let id = self.id();
        self.entities
            .push(json!({"id": format!("p{id}"), "type": "point", "at": at}));
        id
    }

    /// A loop's curves, sharing their corners: each curve's id and whether
    /// it runs the loop's way.
    fn add_loop(&mut self, l: &Loop) -> Vec<(u32, bool)> {
        if let [Seg::Circle { center, radius }] = l.segs.as_slice() {
            let c = self.point(*center);
            let id = self.id();
            self.entities
                .push(json!({"id": format!("c{id}"), "type": "circle",
                "center": format!("p{c}"), "radius": radius}));
            return vec![(id, true)];
        }
        // The corners: each curve's start.
        let corners: Vec<u32> = l
            .segs
            .iter()
            .map(|s| self.point(s.ends().map_or([0.0, 0.0], |(a, _)| a)))
            .collect();
        let n = l.segs.len();
        let mut out = Vec::with_capacity(n);
        for (i, s) in l.segs.iter().enumerate() {
            let (a, b) = (corners[i], corners[(i + 1) % n]);
            let id = self.id();
            match s {
                Seg::Line { .. } => {
                    self.entities
                        .push(json!({"id": format!("c{id}"), "type": "line",
                        "start": format!("p{a}"), "end": format!("p{b}")}));
                    out.push((id, true));
                }
                Seg::Arc { center, ccw, .. } => {
                    let c = self.point(*center);
                    // The model's arcs run counter-clockwise.
                    let (from, to) = if *ccw { (a, b) } else { (b, a) };
                    self.entities
                        .push(json!({"id": format!("c{id}"), "type": "arc",
                        "center": format!("p{c}"), "start": format!("p{from}"),
                        "end": format!("p{to}")}));
                    out.push((id, *ccw));
                }
                Seg::Bezier { points } => {
                    let p1 = self.point(points[1]);
                    let p2 = self.point(points[2]);
                    self.entities
                        .push(json!({"id": format!("c{id}"), "type": "spline",
                        "degree": 3,
                        "control": [format!("p{a}"), format!("p{p1}"), format!("p{p2}"),
                                    format!("p{b}")],
                        "knots": [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]}));
                    out.push((id, true));
                }
                Seg::Circle { .. } => {}
            }
        }
        out
    }

    fn def(&self) -> Value {
        json!({"type": "sketch", "plane": "xy", "entities": self.entities})
    }
}

/// The key of the region a loop of sketch curves bounds.
fn loop_key(curves: &[(u32, bool)]) -> Option<String> {
    segment_keys(curves).and_then(|s| RegionKey::new(s).map(|k| k.to_string()))
}

fn segment_keys(curves: &[(u32, bool)]) -> Option<Vec<SegmentKey>> {
    let c = EntityUid;
    match curves {
        [] => None,
        [(id, _)] => Some(vec![SegmentKey::closed(c(*id))]),
        _ => {
            let n = curves.len();
            Some(
                (0..n)
                    .map(|i| {
                        let (id, forward) = curves[i];
                        let prev = curves[(i + n - 1) % n].0;
                        let next = curves[(i + 1) % n].0;
                        if forward {
                            SegmentKey::between(c(id), c(prev), c(next))
                        } else {
                            SegmentKey::between(c(id), c(next), c(prev))
                        }
                    })
                    .collect(),
            )
        }
    }
}

/// An area as a profile region for the kernel: its outer loop, then its
/// holes, its curves numbered from `next`.
fn region(area: &Area, next: &mut u32) -> Option<ProfileRegion> {
    let mut loops = Vec::new();
    let mut outer_keys = None;
    for l in std::iter::once(&area.outer).chain(&area.holes) {
        let ids: Vec<(u32, bool)> = l
            .segs
            .iter()
            .map(|s| {
                let id = *next;
                *next += 1;
                (id, !matches!(s, Seg::Arc { ccw: false, .. }))
            })
            .collect();
        let keys = segment_keys(&ids)?;
        let segments: Vec<ProfileSegment> = l
            .segs
            .iter()
            .zip(&keys)
            .filter_map(|(s, key)| {
                Some(ProfileSegment {
                    key: key.clone(),
                    geometry: geometry(s)?,
                })
            })
            .collect();
        if outer_keys.is_none() {
            outer_keys = Some(keys);
        }
        loops.push(ProfileLoop { segments });
    }
    Some(ProfileRegion {
        key: RegionKey::new(outer_keys?)?,
        loops,
    })
}

fn angle(center: [f64; 2], p: [f64; 2]) -> f64 {
    (p[1] - center[1]).atan2(p[0] - center[0])
}

/// A curve's geometry for the kernel (arcs counter-clockwise).
fn geometry(s: &Seg) -> Option<SegmentGeometry> {
    Some(match s {
        Seg::Line { start, end } => SegmentGeometry::Line {
            start: *start,
            end: *end,
        },
        Seg::Arc {
            center,
            start,
            end,
            ccw,
        } => {
            let (from, to) = if *ccw { (start, end) } else { (end, start) };
            SegmentGeometry::Arc {
                center: *center,
                radius: ((from[0] - center[0]).hypot(from[1] - center[1])
                    + (to[0] - center[0]).hypot(to[1] - center[1]))
                    / 2.0,
                start_angle: angle(*center, *from),
                end_angle: angle(*center, *to),
            }
        }
        Seg::Circle { center, radius } => SegmentGeometry::Circle {
            center: *center,
            radius: *radius,
            start: 0.0,
        },
        Seg::Bezier { points } => SegmentGeometry::BSpline {
            degree: 3,
            poles: points.to_vec(),
            weights: Vec::new(),
            knots: vec![0.0, 1.0],
            multiplicities: vec![4, 4],
            periodic: false,
        },
    })
}

#[cfg(test)]
mod tests {
    //! The sample board (`core/pcb/testdata/sample.kicad_pcb`, written for
    //! the tests) built as a design on the mock kernel: its outline, holes,
    //! components, placements and properties; a header's STEP model read,
    //! the resistors' models not found and boxes in their place.

    use super::*;
    use crate::exchange::ImportBody;
    use crate::testing::{MockKernel, MockShape};

    /// The sample board in a folder of its own with the header's model
    /// file, and the mock kernel that reads that file.
    fn sample() -> (MockKernel, PathBuf) {
        let dir = crate::testing::unique_temp_dir("board-design");
        std::fs::create_dir_all(dir.join("3d")).unwrap();
        let file = dir.join("sample.kicad_pcb");
        std::fs::write(&file, mitcad_pcb::SAMPLE_BOARD).unwrap();
        std::fs::write(dir.join("3d").join("PinHeader_1x02.step"), "a model").unwrap();
        let kernel = MockKernel::default();
        let model = format!("{}/3d/PinHeader_1x02.step", dir.to_string_lossy()).replace('\\', "/");
        kernel.files.borrow_mut().insert(
            model,
            vec![ImportBody {
                name: Some("Header".to_owned()),
                color: None,
                shape: MockShape::imported("header", 6),
                face_colors: Vec::new(),
            }],
        );
        (kernel, file)
    }

    /// No variables set, models read anywhere.
    fn anywhere() -> ModelReach<'static> {
        ModelReach {
            env: &|_| None,
            folders: None,
        }
    }

    fn design(options: BoardLink) -> BoardDesign {
        let (kernel, file) = sample();
        board_design(
            &kernel,
            mitcad_pcb::SAMPLE_BOARD,
            &file,
            &options,
            anywhere(),
        )
        .unwrap()
    }

    #[test]
    fn a_model_outside_the_folders_given_is_not_read() {
        let (kernel, file) = sample();
        let elsewhere = vec![file.parent().unwrap().join("other")];
        std::fs::create_dir_all(&elsewhere[0]).unwrap();
        let reach = ModelReach {
            env: &|_| None,
            folders: Some(&elsewhere),
        };
        let d = board_design(
            &kernel,
            mitcad_pcb::SAMPLE_BOARD,
            &file,
            &BoardLink::default(),
            reach,
        )
        .unwrap();
        assert_eq!(d.boxes, 3);
        assert!(d.messages.contains(
            &"J1: its 3D model is outside the folders this connection may read, so a box of its \
              courtyard stands for it"
                .to_owned()
        ));
    }

    fn component(state: &DocState, name: &str) -> ComponentUid {
        state
            .assembly
            .components
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no component {name}"))
            .uid
    }

    fn feature_names(state: &DocState, component: ComponentUid) -> Vec<String> {
        state
            .features
            .iter()
            .filter(|f| f.component == component)
            .map(|f| f.name.clone())
            .collect()
    }

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    #[test]
    fn the_sample_board_s_design_has_its_outline_holes_and_parts() {
        let d = design(BoardLink::default());
        let s = &d.state;
        assert_eq!(
            feature_names(s, ComponentUid::ROOT),
            ["Board outline", "Board", "Holes", "Drill"]
        );
        let entities = |i: usize| match &s.features[i].def {
            FeatureDef::Sketch(sketch) => sketch.entities.clone(),
            other => panic!("{other:?}"),
        };
        // The outline's sketch: four lines and the rounded corner, and the
        // round cutout.
        let outline = entities(0);
        let count = |kind: fn(&crate::sketch::EntityKind) -> bool| {
            move |list: &[crate::sketch::Entity]| list.iter().filter(|e| kind(&e.kind)).count()
        };
        let lines = count(|k| matches!(k, crate::sketch::EntityKind::Line { .. }));
        let arcs = count(|k| matches!(k, crate::sketch::EntityKind::Arc { .. }));
        let circles = count(|k| matches!(k, crate::sketch::EntityKind::Circle { .. }));
        assert_eq!(
            (lines(&outline), arcs(&outline), circles(&outline)),
            (4, 1, 1)
        );
        // Two header pins, two mounting holes and the via, in one sketch.
        assert_eq!(d.holes, 5);
        assert_eq!(circles(&entities(2)), 5);
        // R1, R2 and J1; the mounting holes are no parts.
        assert_eq!((d.parts, d.boxes), (3, 2));
        let names: Vec<&str> = s
            .assembly
            .components
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(names, ["R1", "R2", "J1"]);
        // The resistors' models are not found: boxes of their courtyards.
        assert_eq!(
            feature_names(s, component(s, "R1")),
            ["R1 courtyard", "R1 box"]
        );
        assert_eq!(feature_names(s, component(s, "J1")), ["J1 model"]);
        assert_eq!(
            d.messages,
            [
                "R1: its 3D model's file is not found, so a box of its courtyard stands for it",
                "R2: its 3D model's file is not found, so a box of its courtyard stands for it",
            ]
        );
    }

    #[test]
    fn footprints_are_placed_on_their_side_of_the_board() {
        let d = design(BoardLink::default());
        let s = &d.state;
        let placed = |name: &str| {
            s.assembly
                .occurrences_of(component(s, name))
                .next()
                .unwrap()
                .transform
        };
        // R1 on the top face at (20, 15), turned 90 degrees: its x axis
        // along the board's y.
        let r1 = placed("R1");
        assert!(near(r1.apply_point([0.0; 3]), [20.0, 15.0, 1.6]));
        assert!(near(r1.apply_vector([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]));
        assert!(near(r1.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]));
        // J1 on the bottom face at (10, 12), turned 90 degrees and over:
        // its +z points down.
        let j1 = placed("J1");
        assert!(near(j1.apply_point([0.0; 3]), [10.0, 12.0, 0.0]));
        assert!(near(j1.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, -1.0]));
        assert!(near(j1.apply_vector([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]));
        assert!(j1.is_rigid());
        // A point of its own coordinates lands where the file's pad is:
        // pin 2 at (0, -2.54) in the file's footprint, (7.46, 12) on the
        // board.
        assert!(near(j1.apply_point([0.0, -2.54, 0.0]), [7.46, 12.0, 0.0]));
    }

    #[test]
    fn a_model_turns_by_the_negatives_of_its_rotations() {
        let model = mitcad_pcb::Model3d {
            path: String::new(),
            offset: [1.0, 2.0, 3.0],
            scale: [1.0; 3],
            rotate: [0.0, 0.0, 90.0],
            hidden: false,
        };
        let t = model_transform(&model);
        assert!(near(t.apply_point([0.0; 3]), [1.0, 2.0, 3.0]));
        assert!(near(t.apply_vector([1.0, 0.0, 0.0]), [0.0, -1.0, 0.0]));
    }

    #[test]
    fn the_footprints_properties_are_their_components() {
        let d = design(BoardLink::default());
        let s = &d.state;
        let owner = PropertyOwner::Component(component(s, "R1"));
        let text = |set: &str, key: &str| match s.properties.get(owner, set, key) {
            Some(p) => {
                assert_eq!(p.source, Source::Pcb);
                match &p.value {
                    PropertyValue::Text(t) => t.clone(),
                    other => panic!("{other:?}"),
                }
            }
            None => panic!("no {set}/{key}"),
        };
        assert_eq!(text(BOARD_SET, "Reference"), "R1");
        assert_eq!(text(BOARD_SET, "Value"), "10k");
        assert_eq!(
            text(BOARD_SET, "Footprint"),
            "Resistor_SMD:R_0603_1608Metric"
        );
        assert_eq!(text(BOARD_SET, "Side"), "top");
        assert_eq!(text(BOARD_SET, "MPN"), "RES-0603-10K");
        assert_eq!(text("Identity", "Part number"), "RES-0603-10K");
        assert_eq!(text("Identity", "Description"), "Resistor, 0603");
        // J1 has no description of its own: its value and footprint.
        let j1 = PropertyOwner::Component(component(s, "J1"));
        let description = s.properties.get(j1, "Identity", "Description").unwrap();
        assert_eq!(
            description.value,
            PropertyValue::Text("Conn_01x02 PinHeader_1x02_P2.54mm_Vertical".to_owned())
        );
        assert!(s.properties.get(j1, "Identity", "Part number").is_none());
    }

    #[test]
    fn copper_silkscreen_and_mounting_holes_as_chosen() {
        let d = design(BoardLink {
            holes: BoardHoles::Mounting,
            copper: true,
            silkscreen: true,
        });
        assert_eq!(d.holes, 2);
        assert_eq!(
            feature_names(&d.state, ComponentUid::ROOT),
            [
                "Board outline",
                "Board",
                "Copper top",
                "Copper bottom",
                "Silkscreen top",
                "Holes",
                "Drill"
            ]
        );
        assert!(
            d.messages
                .iter()
                .any(|m| m == "texts of the silkscreen are not drawn, so they are left out: 4"),
            "{:?}",
            d.messages
        );
        let none = design(BoardLink {
            holes: BoardHoles::None,
            ..BoardLink::default()
        });
        assert_eq!(none.holes, 0);
        assert_eq!(
            feature_names(&none.state, ComponentUid::ROOT),
            ["Board outline", "Board"]
        );
    }

    #[test]
    fn a_board_without_an_outline_is_refused_in_words() {
        let (kernel, file) = sample();
        let text = r#"(kicad_pcb (version 20240108) (general (thickness 1.6)))"#;
        let error = board_design(&kernel, text, &file, &BoardLink::default(), anywhere())
            .err()
            .unwrap();
        assert!(error.contains("no closed outline"), "{error}");
    }
}
