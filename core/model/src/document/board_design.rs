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
//!   thin bodies on its faces after it, the holes taken out of their
//!   outlines (each outline swept and the sweeps united, checked by a
//!   point inside each; mitcad#3006), their texts' letters laid out from
//!   the kernel's fonts (mitcad#2847), or from a font the board file
//!   embeds (mitcad#3192). With the silkscreen come the artwork drawn on
//!   the solder mask of each side (logos, texts: openings in the mask), a
//!   thin body of its own on the board's face (mitcad#3192).
//! - Each footprint that is a part of the board's bill of materials is a
//!   component named by its reference (one that is only artwork of the
//!   board, with no pads, model or courtyard, is not: its artwork is the
//!   board's; mitcad#3192), placed where the footprint is: on
//!   the top at the board's top face, on the bottom turned over about the
//!   x axis at its bottom face, turned by the footprint's rotation. Its
//!   bodies are its 3D models read from their files, placed by their
//!   offsets, rotations and scales; a footprint without a model that can
//!   be read has a stand-in ([`BOX_HEIGHT`] high) of the first of its
//!   outlines that makes a valid solid, its courtyard, its fabrication
//!   outline, its silkscreen outline or its pads' extent, and a line says
//!   why (mitcad#3193). With the stand-ins off ([`BoardLink::stand_ins`])
//!   such a footprint does not come in. With [`BoardLink::bom_excluded`]
//!   the footprints left out of the bill of materials (not those only of
//!   the board) come in too when their models can be read, their BOM
//!   Structure Reference so that no quantity counts them; without a model
//!   that can be read they stay out. The models' colours in their files
//!   are the bodies' and faces' appearances in the design, as a STEP
//!   import makes them (mitcad#3007, `Builder::model_colors`), which the
//!   link brings in. Its reference, value, footprint and properties are
//!   the component's properties (set `Board`, source `pcb`), and the parts
//!   list's Description and Part number (set `Identity`).

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{BodyAttributes, DocState};
use crate::assembly::{BoardHoles, BoardLink};
use crate::exchange::{ReadOptions, color_key, imported_color_look};
use crate::features::{BaseBody, BaseDef, Brep, FeatureDef, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::{BooleanOp, ExtrudeSpec, FontRequest, Kernel};
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
use crate::properties::{
    BOM_SET, BOM_STRUCTURE_KEY, BaseType, Property, PropertyOwner, PropertyValue, Source,
};
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;
use crate::{EntityUid, RegionKey, SegmentKey};
use mitcad_pcb::{
    Area, Board, BoardText, Footprint, GlyphOutline, HoleChoice, Knockout, Loop, ModelFile,
    ModelSearch, OutlineSource, PathVariables, Seg, TextGlyphs,
};

/// The height of the box that stands for a footprint without a model (mm).
pub(crate) const BOX_HEIGHT: f64 = 1.0;

/// The thickness of the copper bodies (mm): one ounce of copper.
pub(crate) const COPPER_THICKNESS: f64 = 0.035;

/// The thickness of the silkscreen bodies (mm), above the copper.
pub(crate) const SILKSCREEN_THICKNESS: f64 = 0.01;

/// The thickness of the solder mask artwork's bodies (mm, mitcad#3192):
/// on the copper, as the silkscreen, but thinner, so that silkscreen
/// printed over the artwork shows.
pub(crate) const MASK_THICKNESS: f64 = 0.005;

/// The look of the solder mask artwork (mitcad#3192): openings in the mask
/// show the plated copper, unlike the board's green, the silkscreen's
/// white and the copper's own look.
pub(crate) const MASK_LOOK: &str = "gold_polished";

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
    /// The copper, silkscreen and solder mask layers asked for that could
    /// not be built and are left out (mitcad#3009): [`BoardLayer::key`]s.
    pub layers_left_out: Vec<&'static str>,
}

/// An outer copper or silkscreen layer of a side, or its solder mask's
/// artwork (mitcad#3192), built as a thin body.
#[derive(Clone, Copy)]
enum BoardLayer {
    CopperTop,
    CopperBottom,
    SilkscreenTop,
    SilkscreenBottom,
    MaskTop,
    MaskBottom,
}

impl BoardLayer {
    /// Its key in the results (`copper_top`, …).
    fn key(self) -> &'static str {
        match self {
            Self::CopperTop => "copper_top",
            Self::CopperBottom => "copper_bottom",
            Self::SilkscreenTop => "silkscreen_top",
            Self::SilkscreenBottom => "silkscreen_bottom",
            Self::MaskTop => "mask_top",
            Self::MaskBottom => "mask_bottom",
        }
    }

    /// Its body's name.
    fn name(self) -> &'static str {
        match self {
            Self::CopperTop => "Copper top",
            Self::CopperBottom => "Copper bottom",
            Self::SilkscreenTop => "Silkscreen top",
            Self::SilkscreenBottom => "Silkscreen bottom",
            Self::MaskTop => "Mask openings top",
            Self::MaskBottom => "Mask openings bottom",
        }
    }

    /// The line saying it is left out, and why.
    fn left_out(self, why: &str) -> String {
        match self {
            Self::CopperTop => {
                format!(
                    "the copper of the board's top could not be built, so it is left out: {why}"
                )
            }
            Self::CopperBottom => format!(
                "the copper of the board's bottom could not be built, so it is left out: {why}"
            ),
            Self::SilkscreenTop => format!(
                "the silkscreen of the board's top could not be built, so it is left out: {why}"
            ),
            Self::SilkscreenBottom => format!(
                "the silkscreen of the board's bottom could not be built, so it is left out: {why}"
            ),
            Self::MaskTop => format!(
                "the artwork on the solder mask of the board's top could not be built, so it is \
                 left out: {why}"
            ),
            Self::MaskBottom => format!(
                "the artwork on the solder mask of the board's bottom could not be built, so it \
                 is left out: {why}"
            ),
        }
    }

    /// The line saying `lost` of its `total` outlines are missing from its
    /// body (mitcad#3006).
    fn missing(self, lost: usize, total: usize) -> String {
        match self {
            Self::CopperTop => format!(
                "the copper of the board's top is missing {lost} of its {total} outlines (pads, \
                 tracks and drawn shapes): the geometry kernel could not build them"
            ),
            Self::CopperBottom => format!(
                "the copper of the board's bottom is missing {lost} of its {total} outlines \
                 (pads, tracks and drawn shapes): the geometry kernel could not build them"
            ),
            Self::SilkscreenTop => format!(
                "the silkscreen of the board's top is missing {lost} of its {total} outlines \
                 (pads, tracks and drawn shapes): the geometry kernel could not build them"
            ),
            Self::SilkscreenBottom => format!(
                "the silkscreen of the board's bottom is missing {lost} of its {total} outlines \
                 (pads, tracks and drawn shapes): the geometry kernel could not build them"
            ),
            Self::MaskTop => format!(
                "the artwork on the solder mask of the board's top is missing {lost} of its \
                 {total} outlines (drawn shapes and texts): the geometry kernel could not build \
                 them"
            ),
            Self::MaskBottom => format!(
                "the artwork on the solder mask of the board's bottom is missing {lost} of its \
                 {total} outlines (drawn shapes and texts): the geometry kernel could not build \
                 them"
            ),
        }
    }
}

fn choice(holes: BoardHoles) -> HoleChoice {
    match holes {
        BoardHoles::All => HoleChoice::All,
        BoardHoles::Mounting => HoleChoice::Mounting,
        BoardHoles::None => HoleChoice::None,
    }
}

/// MitCad's folders for the variables of boards' 3D model paths
/// (Preferences, mitcad#3110): a variable's name and its folder, for the
/// whole process.
static MODEL_FOLDERS: RwLock<BTreeMap<String, String>> = RwLock::new(BTreeMap::new());

/// Sets MitCad's folders for the variables of boards' 3D model paths
/// (mitcad#3110): a built-in library variable (`KICAD9_3DMODEL_DIR`) or any
/// other name (`ANT3DMDL`) and its folder; names without a name or folder
/// are left out. The application sets them at start and when the
/// preference changes; Insert Board, Update Link, opening a design and the
/// links' change check read them.
pub fn set_board_model_folders(folders: BTreeMap<String, String>) {
    let folders = folders
        .into_iter()
        .map(|(name, folder)| (name.trim().to_owned(), folder.trim().to_owned()))
        .filter(|(name, folder)| !name.is_empty() && !folder.is_empty())
        .collect();
    *MODEL_FOLDERS.write().unwrap_or_else(|e| e.into_inner()) = folders;
}

/// The folders [`set_board_model_folders`] set last (none at start).
pub fn board_model_folders() -> BTreeMap<String, String> {
    MODEL_FOLDERS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Whether a footprint comes into the board's design read with `options`:
/// a part of its bill of materials, or one left out of it when those are
/// asked for (mitcad#3193; it then comes in only with its model). A
/// footprint only of the board never does, nor one that is only artwork
/// (a logo on the solder mask, mitcad#3192), whose artwork is the board's.
pub(crate) fn brought_in(f: &Footprint, options: &BoardLink) -> bool {
    !f.is_artwork() && (f.is_part() || (options.bom_excluded && f.is_bom_excluded()))
}

/// The model files a board's footprints use that the import reads with
/// `options`, as found from the board's folder `dir` with `reach`'s
/// variables (for the link's digest: the same paths the design reads,
/// mitcad#3110; those of the parts left out of the bill of materials when
/// they come in, mitcad#3193).
pub(crate) fn board_models(
    board: &Board,
    dir: &Path,
    reach: &ModelReach<'_>,
    options: &BoardLink,
) -> Vec<PathBuf> {
    let variables = reach.variables();
    let exists = |p: &Path| p.is_file();
    let search = reach.search(&variables, &exists);
    let mut out = Vec::new();
    for f in board.footprints.iter().filter(|f| brought_in(f, options)) {
        for m in f.models.iter().filter(|m| !m.hidden) {
            if let ModelFile::Found(p) = mitcad_pcb::find_model_in(&m.path, dir, &search)
                && !out.contains(&p)
            {
                out.push(p);
            }
        }
    }
    out
}

/// Where a board's 3D models are found and may be read from: the
/// environment's variables, MitCad's folders for variables, and anywhere
/// or only inside some folders (an agent's connection, mitcad#2648).
#[derive(Clone, Copy)]
pub(crate) struct ModelReach<'a> {
    pub env: &'a dyn Fn(&str) -> Option<String>,
    /// MitCad's folders for variables ([`board_model_folders`]).
    pub mapped: &'a BTreeMap<String, String>,
    /// None: anywhere; else only inside these folders.
    pub folders: Option<&'a [PathBuf]>,
}

impl<'a> ModelReach<'a> {
    /// The values of the models' variables besides the environment's:
    /// MitCad's folders, then the board editor's common settings found by
    /// the environment's variables (none when they cannot be read,
    /// mitcad#3110).
    fn variables(&self) -> PathVariables {
        PathVariables {
            mapped: self.mapped.clone(),
            settings: mitcad_pcb::editor_variables(
                self.env,
                &mitcad_pcb::subfolders,
                &mitcad_pcb::read_settings_file,
            ),
        }
    }

    /// The search of the models with `variables` and `exists`.
    fn search<'b>(
        &self,
        variables: &'b PathVariables,
        exists: &'b dyn Fn(&Path) -> bool,
    ) -> ModelSearch<'b>
    where
        'a: 'b,
    {
        ModelSearch {
            env: self.env,
            variables,
            exists,
            subfolders: &mitcad_pcb::subfolders,
        }
    }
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
/// (its folder is `${KIPRJMOD}`), `reach` the environment's variables,
/// MitCad's folders for variables and where its models may be read.
pub(crate) fn board_design<K: Kernel>(
    kernel: &K,
    text: &str,
    file: &Path,
    options: &BoardLink,
    reach: ModelReach<'_>,
) -> Result<BoardDesign, String> {
    let mut steps = BoardSteps::new();
    // The texts' variables the board's project file gives (mitcad#3141).
    let (project, project_unread) = match project_variables(file) {
        Ok(vars) => (vars, false),
        Err(()) => (Vec::new(), true),
    };
    let board = mitcad_pcb::parse_board_with(text, &project)?;
    steps.ended("file_read");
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
        colors: BTreeMap::new(),
    };
    if open > 0 {
        b.messages.push(format!(
            "curves of the board's outline that close no loop are left out: {open}"
        ));
    }
    if project_unread {
        b.messages.push(
            "the board's project file cannot be read, so the text variables it gives are not \
             put in"
                .to_owned(),
        );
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
    // The holes, through the board (the board's only body yet: the thin
    // bodies below have them taken out of their outlines, mitcad#3006).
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
    steps.ended("outline_and_holes");
    // Copper and silkscreen, on the board's faces, with the holes in them
    // and their texts (mitcad#2847). Each layer is built on its own: one
    // that cannot be built is left out with a line saying which and why,
    // the board, its holes and its parts kept (mitcad#3009).
    let t = board.thickness;
    let mut layers_left_out = Vec::new();
    let mut fonts = Fonts::of_board(&board);
    if options.copper {
        // The two sides' outlines, then their bodies built beside each
        // other (side_by_side, mitcad#5043: the union of each side's
        // outlines is most of a board's insert) and added in turn, the top
        // first, as when they were built one after the other. (With them
        // beside each other, the step `copper_top` times both sides'
        // building, `copper_bottom` only the adding of its body.)
        let mut sides = Vec::new();
        for (top, layer) in [
            (true, BoardLayer::CopperTop),
            (false, BoardLayer::CopperBottom),
        ] {
            let name = if top { "F.Cu" } else { "B.Cu" };
            let mut areas = mitcad_pcb::copper(&board, top);
            areas.extend(fonts.layer_texts(kernel, &board, name));
            let knockouts = fonts.layer_knockouts(kernel, &board, name);
            let z = if top {
                [t, t + COPPER_THICKNESS]
            } else {
                [-COPPER_THICKNESS, 0.0]
            };
            sides.push((layer, z, layer_parts(areas, knockouts, &holes)));
        }
        let built = side_by_side(kernel, sides, |kernel, (layer, z, parts)| {
            (layer, thin_layer(kernel, parts, z, layer, &steps))
        });
        for (layer, made) in built {
            if let Err(why) = made.and_then(|made| b.add_thin_layer(made, layer, "copper")) {
                b.messages.push(layer.left_out(&why));
                layers_left_out.push(layer.key());
            }
            steps.ended(layer.key());
        }
    }
    if options.silkscreen {
        for (top, layer) in [
            (true, BoardLayer::SilkscreenTop),
            (false, BoardLayer::SilkscreenBottom),
        ] {
            let name = if top { "F.SilkS" } else { "B.SilkS" };
            let mut areas = mitcad_pcb::silkscreen(&board, top);
            areas.extend(fonts.layer_texts(kernel, &board, name));
            let knockouts = fonts.layer_knockouts(kernel, &board, name);
            let z = if top {
                [
                    t + COPPER_THICKNESS,
                    t + COPPER_THICKNESS + SILKSCREEN_THICKNESS,
                ]
            } else {
                [-COPPER_THICKNESS - SILKSCREEN_THICKNESS, -COPPER_THICKNESS]
            };
            let parts = layer_parts(areas, knockouts, &holes);
            if let Err(why) = b.thin_body(kernel, parts, z, layer, "paint_white", &steps) {
                b.messages.push(layer.left_out(&why));
                layers_left_out.push(layer.key());
            }
            steps.ended(layer.key());
        }
        // The artwork drawn on each side's solder mask (logos, texts), which
        // are openings in the mask: on the copper, under the silkscreen's
        // face, in a look of their own (mitcad#3192). None when the side
        // has none.
        for (top, layer) in [(true, BoardLayer::MaskTop), (false, BoardLayer::MaskBottom)] {
            let name = if top { "F.Mask" } else { "B.Mask" };
            let mut areas = mitcad_pcb::mask(&board, top);
            areas.extend(fonts.layer_texts(kernel, &board, name));
            let knockouts = fonts.layer_knockouts(kernel, &board, name);
            let z = if top {
                [t + COPPER_THICKNESS, t + COPPER_THICKNESS + MASK_THICKNESS]
            } else {
                [-COPPER_THICKNESS - MASK_THICKNESS, -COPPER_THICKNESS]
            };
            let parts = layer_parts(areas, knockouts, &holes);
            if let Err(why) = b.thin_body(kernel, parts, z, layer, MASK_LOOK, &steps) {
                b.messages.push(layer.left_out(&why));
                layers_left_out.push(layer.key());
            }
            steps.ended(layer.key());
        }
    }
    if options.copper || options.silkscreen {
        b.messages.extend(fonts.messages(&board));
    }
    // The footprints, their models found as the link's digest finds them
    // (`board_models`, mitcad#3110).
    let exists = |p: &Path| p.is_file();
    let variables = reach.variables();
    let search = reach.search(&variables, &exists);
    let mut read: BTreeMap<PathBuf, Option<Vec<crate::exchange::ImportBody<K::Shape>>>> =
        BTreeMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut parts = 0;
    let mut boxes = 0;
    // The parts of the bill of materials first, in the file's order, then
    // those left out of it when they come in (mitcad#3193): each takes the
    // same component uid whatever the options, the parts the uids they
    // had before those options were asked for. A footprint that is only
    // artwork (a logo on the solder mask) is drawn with the board's layers
    // and makes no component (mitcad#3192).
    let footprints = board.footprints.iter().filter(|f| f.is_component()).chain(
        board
            .footprints
            .iter()
            .filter(|f| options.bom_excluded && f.is_bom_excluded() && !f.is_artwork()),
    );
    for f in footprints {
        // Its models read first: whether it comes in at all depends on
        // them (mitcad#3193).
        let mut bodies = Vec::new();
        // Each body's colours in its file (its own and its faces'), and
        // its shape as placed, by the bodies' order.
        let mut colors: Vec<ModelColors<K::Shape>> = Vec::new();
        let mut why = None;
        for m in f.models.iter().filter(|m| !m.hidden) {
            match mitcad_pcb::find_model_in(&m.path, dir, &search) {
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
                            source: None,
                        });
                        colors.push(ModelColors {
                            color: body.color,
                            faces: body.face_colors.clone(),
                            read: (!body.face_colors.is_empty() && !place.is_identity())
                                .then(|| body.shape.clone()),
                            shape,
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
        let why = why.unwrap_or("it has no 3D model");
        if bodies.is_empty() {
            // A part left out of the bill of materials comes in only with
            // its model, and without stand-ins nothing stands for a part
            // without one (mitcad#3193).
            // Its component's and occurrence's uids stay taken
            // ([`Builder::reserve_uids`]).
            let shown = base_name(f);
            if !f.is_part() {
                b.messages.push(format!(
                    "{shown}: {why}, so this part left out of the bill of materials does not come \
                     in"
                ));
                b.reserve_uids();
                continue;
            }
            if !options.stand_ins {
                b.messages.push(format!(
                    "{shown}: {why}, and stand-ins are off, so it does not come in"
                ));
                b.reserve_uids();
                continue;
            }
        }
        parts += 1;
        let name = unique_name(f, &mut names);
        let component = b.state.assembly.create(Some(&name), None);
        b.state
            .assembly
            .place(component, root, placement(f, board.thickness));
        b.properties(component, f);
        if !f.is_part() {
            // Not counted in the bill of materials' quantities.
            b.bom_reference(component);
        }
        if !bodies.is_empty() {
            let feature = b.add_def(
                &FeatureDef::Base(BaseDef::new(bodies)),
                &format!("{name} model"),
                component,
            )?;
            b.model_colors(kernel, feature, &name, &colors);
            continue;
        }
        match b.stand_in(kernel, component, &name, f)? {
            Some(source) => {
                boxes += 1;
                b.messages.push(match source {
                    OutlineSource::Courtyard => {
                        format!("{name}: {why}, so a box of its courtyard stands for it")
                    }
                    OutlineSource::Fabrication => {
                        format!("{name}: {why}, so a box of its fabrication outline stands for it")
                    }
                    OutlineSource::Silkscreen => {
                        format!("{name}: {why}, so a box of its silkscreen outline stands for it")
                    }
                    OutlineSource::Pads => {
                        format!("{name}: {why}, so a box of its pads' extent stands for it")
                    }
                });
            }
            None => b.messages.push(format!(
                "{name}: {why}, and it has no courtyard, fabrication or silkscreen outline or pads \
                 to make a box of, so it has no body"
            )),
        }
    }
    steps.ended("components_and_models");
    Ok(BoardDesign {
        state: b.state,
        holes: holes.len(),
        parts,
        boxes,
        messages: b.messages,
        layers_left_out,
    })
}

/// One whole line on standard error, written at once, as the features'
/// timing lines (`recompute.rs`, mitcad#2673): a line another thread
/// writes at the same time stays whole. (A log: the translations' message
/// scan passes its text by.)
macro_rules! stderr_line {
    ($($arg:tt)*) => {{
        let mut text = format!($($arg)*);
        text.push('\n');
        let _ = std::io::stderr().lock().write_all(text.as_bytes());
    }};
}

/// The steps of a board's insert and reading, timed with
/// `MITCAD_LOG_TIMING` (not `0`, as the features' evaluation times,
/// mitcad#4915): a line on standard error as each step ends (`Timing board
/// copper_top: 1234.56 ms`; the steps `file_read`, `outline_and_holes`,
/// each layer's key, `components_and_models`, and in Insert Board
/// `design_built` and `placed`), so that a slow board's log says which
/// step took its time. Nothing is timed without it. (The steps' names are
/// keys, not words: no message to translate.)
pub(crate) struct BoardSteps {
    on: bool,
    last: Instant,
}

impl BoardSteps {
    pub(crate) fn new() -> Self {
        Self {
            on: std::env::var_os("MITCAD_LOG_TIMING").is_some_and(|v| v != "0" && !v.is_empty()),
            last: Instant::now(),
        }
    }

    /// The step `what` ended now: its line.
    pub(crate) fn ended(&mut self, what: &str) {
        if !self.on {
            return;
        }
        let now = Instant::now();
        let ms = now.duration_since(self.last).as_secs_f64() * 1000.0;
        self.last = now;
        stderr_line!("Timing board {what}: {ms:.2} ms");
    }

    /// A part of the step under way that took `took`: its line (`Timing
    /// board copper_top.union: 1234.56 ms`, mitcad#5043), the step's own
    /// line still timing the whole step.
    pub(crate) fn part(&self, what: &str, took: Duration) {
        if !self.on {
            return;
        }
        let ms = took.as_secs_f64() * 1000.0;
        stderr_line!("Timing board {what}: {ms:.2} ms");
    }

    /// A part of the step under way that the kernel refused, and why: its
    /// line (`Timing board copper_top.union_in_plane refused: <why>`,
    /// mitcad#5994), so that a log whose layer took the slower way says
    /// what stopped the faster one.
    pub(crate) fn refused(&self, what: &str, why: &str) {
        if !self.on {
            return;
        }
        stderr_line!("Timing board {what} refused: {why}");
    }
}

/// A footprint's name: its reference, else its footprint's name.
fn base_name(f: &Footprint) -> String {
    let base = if f.reference.trim().is_empty() || f.reference.contains('?') {
        f.name().to_owned()
    } else {
        f.reference.trim().to_owned()
    };
    if base.is_empty() {
        "Footprint".to_owned()
    } else {
        base
    }
}

/// A component's name: the footprint's ([`base_name`]), made unique among
/// `names`.
fn unique_name(f: &Footprint, names: &mut Vec<String>) -> String {
    let base = base_name(f);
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

/// A side's outlines and knockout texts with the holes taken out, for its
/// thin body (mitcad#3006, mitcad#3141).
fn layer_parts(
    areas: Vec<Area>,
    knockouts: Vec<Knockout>,
    holes: &[mitcad_pcb::Drill],
) -> Vec<mitcad_pcb::LayerPart> {
    let mut parts = mitcad_pcb::layer_parts(areas, holes);
    parts.extend(mitcad_pcb::knockout_parts(knockouts, holes));
    parts
}

/// The text variables of the board's project file beside it
/// (`<board>.kicad_pro`, its `text_variables`: names and their values;
/// mitcad#3141): none when there is no such file; Err when it cannot be
/// read.
fn project_variables(file: &Path) -> Result<Vec<(String, String)>, ()> {
    let text = match std::fs::read_to_string(file.with_extension("kicad_pro")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(()),
    };
    let json: Value = serde_json::from_str(&text).map_err(|_| ())?;
    Ok(json
        .get("text_variables")
        .and_then(Value::as_object)
        .map(|vars| {
            vars.iter()
                .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default())
}

/// The fonts' outlines of a board's texts (mitcad#2847), asked of the
/// kernel: the capitals' height once for each font and style; and what
/// could not be drawn as the file has it. A font the board file embeds
/// comes before the computer's of the same name (mitcad#3192).
#[derive(Default)]
struct Fonts {
    /// The capitals' height of each font and style (family, bold,
    /// italic); None when the font gives no letters.
    caps: BTreeMap<(String, bool, bool), Option<f64>>,
    /// The fonts the board file embeds that can be read (mitcad#3192).
    embedded: Vec<EmbeddedFace>,
    /// The fonts it embeds that cannot be read: not decoded, or no font.
    unreadable: usize,
    /// The layers whose texts were laid out.
    layers: Vec<&'static str>,
    /// Texts in a font this computer does not have, drawn in the default
    /// one.
    substituted: usize,
    /// Texts whose letters could not be made.
    failed: usize,
}

/// A font the board file embeds, read (mitcad#3192): its family and style
/// as its name table gives them, which a text's font names.
struct EmbeddedFace {
    family: String,
    bold: bool,
    italic: bool,
    font: crate::sketch::fonts::FontData,
}

/// A text's characters in a font read here (one the board file embeds, or
/// the bundled single-line one, whose strokes are drawn with the text's
/// pen). Its capitals' height is the top of its A (else of its H); the
/// layout needs it only for the board program's own font.
fn shaped_glyphs(font: &crate::sketch::fonts::FontData, t: &BoardText) -> TextGlyphs {
    let shaped = font.shape(&t.text, t.italic).glyphs;
    let cap_height = if shaped.cap_height > 0.0 {
        shaped.cap_height
    } else {
        font.shape("H", false)
            .glyphs
            .glyphs
            .first()
            .into_iter()
            .flat_map(|g| g.contours.iter().flatten().flatten())
            .map(|p| p[1])
            .reduce(f64::max)
            .unwrap_or(0.0)
    };
    TextGlyphs {
        cap_height,
        strokes: font.has_open_strokes(),
        glyphs: shaped
            .glyphs
            .into_iter()
            .map(|g| GlyphOutline {
                advance: g.advance,
                contours: g.contours,
            })
            .collect(),
    }
}

impl Fonts {
    /// The fonts of `board`: those its file embeds read (mitcad#3192), the
    /// rest asked of the kernel.
    fn of_board(board: &Board) -> Self {
        let mut fonts = Self::default();
        for e in &board.embedded_fonts {
            let font = e
                .data
                .clone()
                .and_then(|bytes| crate::sketch::fonts::FontData::from_bytes(bytes, 0).ok())
                .filter(|f| !f.family().is_empty());
            match font {
                Some(font) => fonts.embedded.push(EmbeddedFace {
                    family: font.family(),
                    bold: font.is_bold(),
                    italic: font.is_italic(),
                    font,
                }),
                None => fonts.unreadable += 1,
            }
        }
        fonts
    }

    /// A text's characters in a font the board file embeds, when its font
    /// is one (mitcad#3192): of the embedded faces of its family, the one
    /// of its style, else the closest (an upright face slanted for an
    /// italic text).
    fn embedded_glyphs(&self, t: &BoardText) -> Option<TextGlyphs> {
        let face = t.face.as_deref()?;
        let e = self
            .embedded
            .iter()
            .filter(|e| e.family.eq_ignore_ascii_case(face))
            .min_by_key(|e| usize::from(e.bold != t.bold) + usize::from(e.italic != t.italic))?;
        Some(shaped_glyphs(&e.font, t))
    }

    /// The letters of the board's texts and text boxes on `layer` as areas,
    /// with the text boxes' borders (mitcad#3141); its knockout texts are
    /// [`Fonts::layer_knockouts`].
    fn layer_texts<K: Kernel>(
        &mut self,
        kernel: &K,
        board: &Board,
        layer: &'static str,
    ) -> Vec<Area> {
        self.layers.push(layer);
        let mut out = Vec::new();
        for t in board
            .texts
            .iter()
            .filter(|t| t.layer == layer && !t.knockout)
        {
            match self.glyphs(kernel, t) {
                Some(glyphs) => out.extend(mitcad_pcb::text_areas(t, &glyphs)),
                None => self.failed += 1,
            }
        }
        for b in board.text_boxes.iter().filter(|b| b.text.layer == layer) {
            let glyphs = self.glyphs(kernel, &b.text).unwrap_or_else(|| {
                // Its border without its letters.
                self.failed += 1;
                TextGlyphs::default()
            });
            out.extend(mitcad_pcb::text_box_areas(b, &glyphs));
        }
        out
    }

    /// The board's knockout texts on `layer`: each one's box with its
    /// letters to be cut out of it (mitcad#3141).
    fn layer_knockouts<K: Kernel>(
        &mut self,
        kernel: &K,
        board: &Board,
        layer: &str,
    ) -> Vec<Knockout> {
        let mut out = Vec::new();
        for t in board
            .texts
            .iter()
            .filter(|t| t.layer == layer && t.knockout)
        {
            match self.glyphs(kernel, t) {
                Some(glyphs) => out.extend(mitcad_pcb::knockout(t, &glyphs)),
                None => self.failed += 1,
            }
        }
        out
    }

    /// A text's characters in its font (the default one for the board
    /// program's own font, as the file names none; a font the board file
    /// embeds before the computer's, mitcad#3192), with the capitals'
    /// height measured at the top of an H.
    fn glyphs<K: Kernel>(&mut self, kernel: &K, t: &BoardText) -> Option<TextGlyphs> {
        if let Some(glyphs) = self.embedded_glyphs(t) {
            return Some(glyphs);
        }
        let family = t.face.as_deref().unwrap_or("");
        // The bundled single-line font: the kernel does not know it.
        if let Some(font) = crate::sketch::fonts::bundled(family) {
            return Some(shaped_glyphs(font, t));
        }
        let request = FontRequest {
            family,
            bold: t.bold,
            italic: t.italic,
            text: &t.text,
        };
        let found = kernel.font_glyphs(&request).ok()?;
        if found.fallback && t.face.is_some() {
            self.substituted += 1;
        }
        let key = (family.to_owned(), t.bold, t.italic);
        let cap_height = match self.caps.get(&key) {
            Some(cap) => *cap,
            None => {
                let cap = if found.cap_height > 0.0 {
                    Some(found.cap_height)
                } else {
                    kernel
                        .font_glyphs(&FontRequest {
                            text: "H",
                            ..request
                        })
                        .ok()
                        .and_then(|h| {
                            h.glyphs
                                .first()
                                .into_iter()
                                .flat_map(|g| g.contours.iter().flatten().flatten())
                                .map(|p| p[1])
                                .reduce(f64::max)
                        })
                        .filter(|c| *c > 0.0)
                };
                self.caps.insert(key, cap);
                cap
            }
        }?;
        Some(TextGlyphs {
            cap_height,
            strokes: false,
            glyphs: found
                .glyphs
                .into_iter()
                .map(|g| GlyphOutline {
                    advance: g.advance,
                    contours: g.contours,
                })
                .collect(),
        })
    }

    /// What of the texts of the layers laid out is not drawn as the file
    /// has it, one line each.
    fn messages(&self, board: &Board) -> Vec<String> {
        let on = |layer: &str| self.layers.contains(&layer);
        let mut out = Vec::new();
        if self.unreadable > 0 {
            out.push(format!(
                "fonts embedded in the board file that cannot be read are left out, and their \
                 texts drawn in the computer's fonts: {}",
                self.unreadable
            ));
        }
        if self.failed > 0 {
            out.push(format!(
                "texts whose letters cannot be made in their font are left out: {}",
                self.failed
            ));
        }
        if self.substituted > 0 {
            out.push(format!(
                "texts in a font this computer does not have are drawn in the default font: {}",
                self.substituted
            ));
        }
        let boxed = board.text_boxes.iter().map(|b| &b.text);
        let unknown = board
            .texts
            .iter()
            .chain(boxed)
            .filter(|t| on(&t.layer) && t.names_variable())
            .count();
        if unknown > 0 {
            out.push(format!(
                "texts naming a variable that neither the board file nor its project file gives \
                 are drawn as written: {unknown}"
            ));
        }
        out
    }
}

/// A footprint model's body's colours in its file (mitcad#3007): its own
/// and its faces' coloured on their own, by the face's index in the shape
/// as read (`read`, kept when the model's placement made another shape),
/// and the shape as placed in the component (`shape`).
struct ModelColors<S> {
    color: Option<[f64; 3]>,
    faces: Vec<crate::exchange::FaceColor>,
    read: Option<S>,
    shape: S,
}

struct Builder {
    state: DocState,
    messages: Vec<String>,
    /// The appearances made for the models' colours, by their keys
    /// ([`crate::exchange::color_key`]): one for each colour.
    colors: BTreeMap<[u8; 3], String>,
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

    /// The appearance of a model's colour in the board's design, made the
    /// first time a body or face of that colour needs it.
    fn color_look(&mut self, color: [f64; 3]) -> String {
        let key = color_key(color);
        if let Some(id) = self.colors.get(&key) {
            return id.clone();
        }
        let id = (1..)
            .map(|n| format!("custom{n}"))
            .find(|id| self.state.appearances.iter().all(|a| a.id != *id))
            .expect("a free appearance id");
        self.state
            .appearances
            .push(imported_color_look(color, id.clone()));
        self.colors.insert(key, id.clone());
        id
    }

    /// The bodies of a footprint's model feature `feature` (of the component
    /// `name`) take their colours in their files as appearances, as an
    /// import gives them (mitcad#2423, mitcad#2313; mitcad#3007): a body its
    /// colour's, and a face coloured on its own its colour's, the face
    /// `<feature>:import(<n>)`, `n` its body's first face (the faces of the
    /// bodies before it counted) plus its index. The model's placement keeps
    /// the faces' order; a face that cannot be followed through it shows the
    /// body's colour, said in words. The link brings the appearances in as
    /// a linked design's (`linked_looks.rs`) and follows them when the board
    /// is read again.
    fn model_colors<K: Kernel>(
        &mut self,
        kernel: &K,
        feature: FeatureUid,
        name: &str,
        colors: &[ModelColors<K::Shape>],
    ) {
        let painted = colors.iter().any(|c| !c.faces.is_empty());
        let mut first_face = Some(0u32);
        let mut lost = 0usize;
        for (i, body) in (0u32..).zip(colors) {
            let count = if painted {
                kernel.face_count(&body.shape).ok()
            } else {
                None
            };
            let mut attributes = BodyAttributes::default();
            let body_key = body.color.map(color_key);
            if let Some(color) = body.color {
                attributes.appearance = Some(self.color_look(color));
            }
            // The faces of the placed shape are those of the shape read, in
            // its order, where the placement kept their number.
            let followed = match (&body.read, count) {
                (_, None) => false,
                (None, Some(_)) => true,
                (Some(read), Some(n)) => kernel.face_count(read).ok() == Some(n),
            };
            for face in &body.faces {
                if Some(color_key(face.color)) == body_key {
                    continue;
                }
                let number = first_face
                    .filter(|_| followed && count.is_some_and(|n| face.face < n))
                    .and_then(|first| first.checked_add(u32::try_from(face.face).ok()?));
                let Some(number) = number else {
                    lost += 1;
                    continue;
                };
                let face_name =
                    FaceName::new(feature, "import", Some(RoleKey::Index(number))).to_string();
                let id = self.color_look(face.color);
                attributes.face_appearances.insert(face_name, id);
            }
            if attributes.appearance.is_some() || !attributes.face_appearances.is_empty() {
                self.state
                    .body_attributes
                    .insert(BodyUid::new(feature, i), attributes);
            }
            first_face = first_face
                .zip(count)
                .and_then(|(first, n)| first.checked_add(u32::try_from(n).ok()?));
        }
        if lost > 0 {
            self.messages.push(format!(
                "{name}: faces of their own color in its 3D model that are not found in its \
                 body show the body's color: {lost}"
            ));
        }
    }

    /// A side's thin outlines (its copper or silkscreen, `layer`) between
    /// the heights `z` as one base body named after the layer, the `holes`
    /// taken out of them (none when there are no outlines; mitcad#3006).
    /// Each outline is swept on its own, a hole wholly inside it a hole of
    /// its profile and a hole crossing its edge cut out of its sweep, and
    /// the kernel's union of them all is checked by a point inside each
    /// outline: OCCT's single fuse of a board's 975 sweeps of top copper
    /// lost 15% of it without an error where two tracks met in a bend.
    /// Outlines that cannot be built, or that the body misses, are counted
    /// in a line; an error (why) when none can be built or they cannot be
    /// united, and the layer is then left out (mitcad#3009).
    /// `parts` are the outlines with the holes taken out ([`layer_parts`]);
    /// a knockout text's box has its letters cut out of its sweep with the
    /// holes that cross its edge (mitcad#3141).
    fn thin_body<K: Kernel>(
        &mut self,
        kernel: &K,
        parts: Vec<mitcad_pcb::LayerPart>,
        z: [f64; 2],
        layer: BoardLayer,
        appearance: &str,
        steps: &BoardSteps,
    ) -> Result<(), String> {
        let made = thin_layer(kernel, parts, z, layer, steps)?;
        self.add_thin_layer(made, layer, appearance)
    }

    /// A thin layer's body built by [`thin_layer`] added: the line of its
    /// outlines the body misses, then its base feature (nothing for a
    /// layer without one).
    fn add_thin_layer(
        &mut self,
        made: Option<ThinLayer>,
        layer: BoardLayer,
        appearance: &str,
    ) -> Result<(), String> {
        let Some(made) = made else {
            return Ok(());
        };
        if made.lost > 0 {
            self.messages.push(layer.missing(made.lost, made.total));
        }
        let data = made.data?;
        let body = BaseBody {
            name: Some(layer.name().to_owned()),
            color: None,
            mesh: false,
            brep: Brep::new(data),
            number: None,
            first_face: None,
            cage: None,
            material: None,
            appearance: None,
            face_appearances: BTreeMap::new(),
            source: None,
        };
        let uid = self.add_def(
            &FeatureDef::Base(BaseDef::new(vec![body])),
            layer.name(),
            ComponentUid::ROOT,
        )?;
        // Its one body, which no later feature cuts (the drills come
        // before it), named after the layer, as the design's bodies are
        // listed and linked (else it would be `Body<n>`).
        let body = BodyUid::new(uid, 0);
        self.look(body, appearance);
        self.state.body_names.insert(body, layer.name().to_owned());
        Ok(())
    }
}

/// A thin layer's body as [`thin_layer`] builds it, not yet added: its
/// B-rep data (or why the kernel could not give it), and how many of its
/// `total` outlines it misses (`lost`).
struct ThinLayer {
    data: Result<Vec<u8>, String>,
    lost: usize,
    total: usize,
}

/// The kernel's work of [`Builder::thin_body`] (mitcad#5043: on the kernel
/// alone, so that the two sides' copper can be built beside each other,
/// [`side_by_side`]): the layer's outlines swept between `z0` and `z1`, the
/// holes and letters cut out, their union checked by a point inside each
/// outline, and its B-rep data. None for a layer without outlines, or
/// none built without a reason; an error (why) when none can be built or
/// they cannot be united.
fn thin_layer<K: Kernel>(
    kernel: &K,
    parts: Vec<mitcad_pcb::LayerPart>,
    [z0, z1]: [f64; 2],
    layer: BoardLayer,
    steps: &BoardSteps,
) -> Result<Option<ThinLayer>, String> {
    if parts.is_empty() {
        return Ok(None);
    }
    // The parts of the layer's step, timed (BoardSteps::part,
    // mitcad#5043): the outlines' sweeps, the holes' and letters' cuts,
    // the union, the check of the points inside, the body's B-rep.
    let key = layer.key();
    let (mut sweeps, mut cuts) = (Duration::ZERO, Duration::ZERO);
    let total = parts.len();
    let mut next = 1u32;
    let sweep = |regions: &[ProfileRegion], start: f64, end: f64| {
        kernel.extrude(&ExtrudeSpec {
            feature: FeatureUid(0),
            frame: SketchFrame::XY,
            regions,
            direction: [0.0, 0.0, 1.0],
            start,
            end,
        })
    };
    // Each outline's solids, and the points inside the outlines built.
    let mut solids = Vec::new();
    let mut probes = Vec::new();
    let mut lost = 0usize;
    // Why the first outline that could not be built could not.
    let mut why: Option<String> = None;
    for part in &parts {
        let Some(profile) = region(&part.area, &mut next) else {
            lost += 1;
            why.get_or_insert_with(|| "an outline has no curves".to_owned());
            continue;
        };
        let swept = Instant::now();
        let shape = sweep(std::slice::from_ref(&profile), z0, z1);
        sweeps += swept.elapsed();
        let shape = match shape {
            Ok(shape) => shape,
            Err(e) => {
                lost += 1;
                why.get_or_insert_with(|| e.to_string());
                continue;
            }
        };
        if part.cut_by.is_empty() && part.knocked_out.is_empty() {
            solids.push(shape);
        } else {
            // The holes that cross its edge, and a knockout text's
            // letters, through it.
            let cutting = Instant::now();
            let tools: Vec<ProfileRegion> = part
                .cut_by
                .iter()
                .chain(&part.knocked_out)
                .filter_map(|a| region(a, &mut next))
                .collect();
            let cut = sweep(tools.as_slice(), z0 - 1.0, z1 + 1.0)
                .and_then(|tool| kernel.boolean(BooleanOp::Cut, &[&shape], &tool));
            cuts += cutting.elapsed();
            let cut = match cut {
                Ok(cut) => cut,
                Err(e) => {
                    lost += 1;
                    why.get_or_insert_with(|| e.to_string());
                    continue;
                }
            };
            if cut.touched.first().copied().unwrap_or(false) {
                solids.extend(
                    cut.pieces
                        .into_iter()
                        .filter(|p| p.sources.contains(&0))
                        .map(|p| p.shape),
                );
            } else {
                solids.push(shape);
            }
        }
        if let Some(p) = part.probe {
            probes.push([p[0], p[1], (z0 + z1) / 2.0]);
        }
    }
    steps.part(&format!("{key}.sweeps"), sweeps);
    steps.part(&format!("{key}.cuts"), cuts);
    if solids.is_empty() {
        // None could be built (all drilled away is no body either).
        return match why {
            Some(why) => Err(why),
            None => Ok(None),
        };
    }
    let shape = if solids.len() == 1 {
        solids.pop().expect("one solid")
    } else {
        let all: Vec<&K::Shape> = solids.iter().collect();
        // The outlines' caps united in the layer's plane and swept once
        // (mitcad#5994: the union of a reported board's hundreds of
        // tracks and pads as solids took 110 to 160 s a side); where the
        // kernel cannot (a solid that is no straight prism through the
        // layer, a union in the plane that fails its checks), the union of
        // the solids as before.
        let flat = Instant::now();
        let united = kernel.unite_flat_layer(&all, [z0, z1]);
        steps.part(&format!("{key}.union_in_plane"), flat.elapsed());
        match united {
            Ok(shape) => shape,
            Err(e) => {
                steps.refused(&format!("{key}.union_in_plane"), &e.to_string());
                let uniting = Instant::now();
                let united = kernel.unite(&all).map_err(|e| e.to_string());
                steps.part(&format!("{key}.union"), uniting.elapsed());
                united?
            }
        }
    };
    // Every outline built must be in the body; a kernel that cannot
    // tell where a point lies leaves this check out.
    let checking = Instant::now();
    if !probes.is_empty()
        && let Ok(inside) = kernel.points_inside(&shape, &probes)
    {
        lost += inside.iter().filter(|i| !**i).count();
    }
    steps.part(&format!("{key}.inside_check"), checking.elapsed());
    let writing = Instant::now();
    let data = kernel.brep_data(&shape).map_err(|e| e.to_string());
    steps.part(&format!("{key}.brep"), writing.elapsed());
    Ok(Some(ThinLayer { data, lost, total }))
}

/// The stack of a thread that builds a layer beside the insert's own
/// (the geometry kernel recurses deeply), as the recompute's workers'.
const LAYER_STACK: usize = 64 << 20;

/// `work` done on each item, the first on this thread with `kernel`, each
/// other on a thread of its own with a fork of it ([`Kernel::fork`]), all
/// beside each other (mitcad#5043: the two sides' copper of a reported
/// board, united one after the other, took 150 to 200 s each); the results
/// in the items' order. Where the kernel has no fork for each, one after
/// another on this thread; an item whose thread did not start, on this
/// thread after the first. A panic in `work` goes on in the caller.
fn side_by_side<K: Kernel, T: Send, R: Send>(
    kernel: &K,
    items: Vec<T>,
    work: impl Fn(&K, T) -> R + Sync,
) -> Vec<R> {
    let mut items = items.into_iter();
    let Some(first) = items.next() else {
        return Vec::new();
    };
    let rest: Vec<T> = items.collect();
    let forks: Vec<K> = rest.iter().map_while(|_| kernel.fork()).collect();
    if forks.len() < rest.len() {
        let mut done = vec![work(kernel, first)];
        done.extend(rest.into_iter().map(|item| work(kernel, item)));
        return done;
    }
    // Each other item in a slot of its own, taken by its thread, or here
    // where the thread did not start.
    let slots: Vec<std::sync::Mutex<Option<T>>> = rest
        .into_iter()
        .map(|item| std::sync::Mutex::new(Some(item)))
        .collect();
    let take = |slot: &std::sync::Mutex<Option<T>>| {
        slot.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    };
    std::thread::scope(|scope| {
        let (work, take) = (&work, &take);
        let threads: Vec<_> = forks
            .into_iter()
            .zip(&slots)
            .map(|(fork, slot)| {
                std::thread::Builder::new()
                    .name("mitcad-board-layer".to_owned())
                    .stack_size(LAYER_STACK)
                    .spawn_scoped(scope, move || {
                        fork.worker_thread(|| take(slot).map(|item| work(&fork, item)))
                    })
                    .ok()
            })
            .collect();
        let mut done = vec![work(kernel, first)];
        for (thread, slot) in threads.into_iter().zip(&slots) {
            let made = thread.and_then(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            });
            done.push(match made {
                Some(made) => made,
                None => work(kernel, take(slot).expect("an item no thread took")),
            });
        }
        done
    })
}

impl Builder {
    /// A stand-in of a footprint without a model in its component
    /// (mitcad#3193): the first of its outlines
    /// ([`Footprint::stand_in_outlines`]: its courtyard, fabrication
    /// outline, silkscreen outline, pads' extent) that the kernel extrudes
    /// [`BOX_HEIGHT`] high into a valid solid, as a sketch of its loops
    /// (`<name> courtyard`, `… fabrication outline`, `… silkscreen
    /// outline`, `… pads`) extruded (`<name> box`); which it was, or None
    /// when none could be made.
    fn stand_in<K: Kernel>(
        &mut self,
        kernel: &K,
        component: ComponentUid,
        name: &str,
        f: &Footprint,
    ) -> Result<Option<OutlineSource>, String> {
        for (source, loops) in f.stand_in_outlines() {
            if !solid_outline(kernel, &loops) {
                continue;
            }
            let mut sketch = Sketch::default();
            let mut keys = Vec::new();
            for l in &loops {
                let curves = sketch.add_loop(l);
                keys.extend(loop_key(&curves));
            }
            if keys.len() != loops.len() {
                continue;
            }
            let sketch_name = match source {
                OutlineSource::Courtyard => "courtyard",
                OutlineSource::Fabrication => "fabrication outline",
                OutlineSource::Silkscreen => "silkscreen outline",
                OutlineSource::Pads => "pads",
            };
            let s = self.add(sketch.def(), &format!("{name} {sketch_name}"), component)?;
            let profiles: Vec<Value> = keys
                .iter()
                .map(|r| json!({"sketch": s.to_string(), "region": r}))
                .collect();
            self.add(
                json!({"type": "extrude", "profiles": profiles,
                       "extent": {"type": "distance", "distance": BOX_HEIGHT},
                       "operation": "new_body"}),
                &format!("{name} box"),
                component,
            )?;
            return Ok(Some(source));
        }
        Ok(None)
    }

    /// The component and occurrence uids of a footprint that does not come
    /// in stay taken (mitcad#3193), so that the others keep theirs whatever
    /// the options: the link follows a component by its occurrence's uid
    /// and its own (`link_tree.rs`, `tree_selection`), and a part that took
    /// another's occurrence uid would become a new component (`R1 (1)`)
    /// when the board is read again with other options.
    fn reserve_uids(&mut self) {
        self.state.assembly.next_component += 1;
        self.state.assembly.next_occurrence += 1;
    }

    /// A part left out of the bill of materials (mitcad#3193) is not
    /// counted there: its BOM Structure is Reference, as the file gives it
    /// (source `pcb`, which the link follows).
    fn bom_reference(&mut self, component: ComponentUid) {
        self.state.properties.put(
            PropertyOwner::Component(component),
            BOM_SET,
            Property::new(
                BOM_STRUCTURE_KEY,
                BaseType::Text,
                PropertyValue::Text(super::BomStructure::Reference.as_str().to_owned()),
                Source::Pcb,
            ),
        );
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

/// Whether each of a stand-in's loops makes a solid (mitcad#3193): the
/// kernel extrudes it [`BOX_HEIGHT`] high, and its checker, where it has
/// one, finds the solid valid.
fn solid_outline<K: Kernel>(kernel: &K, loops: &[Loop]) -> bool {
    let mut next = 1u32;
    !loops.is_empty()
        && loops.iter().all(|l| {
            let Some(profile) = region(&Area::new(l.clone()), &mut next) else {
                return false;
            };
            let spec = ExtrudeSpec {
                feature: FeatureUid(0),
                frame: SketchFrame::XY,
                regions: std::slice::from_ref(&profile),
                direction: [0.0, 0.0, 1.0],
                start: 0.0,
                end: BOX_HEIGHT,
            };
            match kernel.extrude(&spec) {
                Ok(shape) => kernel.is_valid(&shape).unwrap_or(true),
                Err(_) => false,
            }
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

    /// No folders of MitCad's for variables.
    static NO_FOLDERS: BTreeMap<String, String> = BTreeMap::new();

    /// No variables set, models read anywhere.
    fn anywhere() -> ModelReach<'static> {
        ModelReach {
            env: &|_| None,
            mapped: &NO_FOLDERS,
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
            mapped: &NO_FOLDERS,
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

    /// The sample board whose header's model path names `${variable}`
    /// (no environment sets it), the model in a folder `parts` beside the
    /// board's, which the mock kernel reads: the kernel, the board's file,
    /// its text and the parts folder (mitcad#3110).
    fn header_elsewhere(variable: &str) -> (MockKernel, PathBuf, String, PathBuf) {
        let (kernel, file) = sample();
        let parts = file.parent().unwrap().join("parts");
        std::fs::create_dir_all(&parts).unwrap();
        std::fs::write(parts.join("PinHeader_1x02.step"), "a model").unwrap();
        let model = format!("{}/PinHeader_1x02.step", parts.to_string_lossy()).replace('\\', "/");
        kernel.files.borrow_mut().insert(
            model,
            vec![ImportBody {
                name: Some("Header".to_owned()),
                color: None,
                shape: MockShape::imported("header", 6),
                face_colors: Vec::new(),
            }],
        );
        let text = mitcad_pcb::SAMPLE_BOARD.replace(
            "${KIPRJMOD}/3d/PinHeader_1x02.step",
            &format!("${{{variable}}}/PinHeader_1x02.step"),
        );
        assert_ne!(text, mitcad_pcb::SAMPLE_BOARD);
        (kernel, file, text, parts)
    }

    const UNSET: &str = "J1: its 3D model's path uses a variable that is not set on this \
                         computer, so a box of its courtyard stands for it";

    #[test]
    fn a_variable_of_the_editor_settings_finds_the_model_without_the_environment() {
        let (kernel, file, text, parts) = header_elsewhere("ANT3DMDL");
        let options = BoardLink::default();
        // Set nowhere: a box, said in words.
        let d = board_design(&kernel, &text, &file, &options, anywhere()).unwrap();
        assert_eq!(d.boxes, 3);
        assert!(d.messages.contains(&UNSET.to_owned()), "{:?}", d.messages);
        // The board editor's common settings of version 9.0 in its own
        // settings folder give the variable's value.
        let settings = file.parent().unwrap().join("editor-settings");
        std::fs::create_dir_all(settings.join("9.0")).unwrap();
        let common = json!({"environment": {"vars": {"ANT3DMDL": parts.to_string_lossy()}}});
        std::fs::write(
            settings.join("9.0").join(mitcad_pcb::EDITOR_SETTINGS_FILE),
            common.to_string(),
        )
        .unwrap();
        let settings = settings.to_string_lossy().into_owned();
        let env = move |name: &str| (name == "KICAD_CONFIG_HOME").then(|| settings.clone());
        let reach = ModelReach {
            env: &env,
            mapped: &NO_FOLDERS,
            folders: None,
        };
        let d = board_design(&kernel, &text, &file, &options, reach).unwrap();
        assert_eq!(d.boxes, 2, "{:?}", d.messages);
        assert!(
            !d.messages.iter().any(|m| m.starts_with("J1:")),
            "{:?}",
            d.messages
        );
        // The link's digest covers the same model file.
        let board = mitcad_pcb::parse_board(&text).unwrap();
        assert_eq!(
            board_models(&board, file.parent().unwrap(), &reach, &options),
            vec![parts.join("PinHeader_1x02.step")]
        );
    }

    #[test]
    fn mitcad_s_folder_for_a_variable_finds_the_model_within_the_folders_allowed() {
        let (kernel, file, text, parts) = header_elsewhere("MY_HEADERS");
        let options = BoardLink::default();
        let mapped: BTreeMap<String, String> = [(
            "MY_HEADERS".to_owned(),
            parts.to_string_lossy().into_owned(),
        )]
        .into();
        let reach = ModelReach {
            env: &|_| None,
            mapped: &mapped,
            folders: None,
        };
        let d = board_design(&kernel, &text, &file, &options, reach).unwrap();
        assert_eq!(d.boxes, 2, "{:?}", d.messages);
        // A connection's folders still decide what may be read.
        let elsewhere = vec![file.parent().unwrap().join("other")];
        std::fs::create_dir_all(&elsewhere[0]).unwrap();
        let reach = ModelReach {
            folders: Some(&elsewhere),
            ..reach
        };
        let d = board_design(&kernel, &text, &file, &options, reach).unwrap();
        assert_eq!(d.boxes, 3);
        assert!(d.messages.contains(
            &"J1: its 3D model is outside the folders this connection may read, so a box of its \
              courtyard stands for it"
                .to_owned()
        ));
        // The folder holding the model allowed: read.
        let allowed = vec![parts.clone()];
        let reach = ModelReach {
            folders: Some(&allowed),
            ..reach
        };
        let d = board_design(&kernel, &text, &file, &options, reach).unwrap();
        assert_eq!(d.boxes, 2, "{:?}", d.messages);
    }

    #[test]
    fn unreadable_editor_settings_leave_the_other_values() {
        let (kernel, file, text, parts) = header_elsewhere("MY_HEADERS");
        let settings = file.parent().unwrap().join("damaged-settings");
        std::fs::create_dir_all(settings.join("9.0")).unwrap();
        std::fs::write(
            settings.join("9.0").join(mitcad_pcb::EDITOR_SETTINGS_FILE),
            "{\"environment\": {\"vars\": ",
        )
        .unwrap();
        let settings = settings.to_string_lossy().into_owned();
        let env = move |name: &str| (name == "KICAD_CONFIG_HOME").then(|| settings.clone());
        let mapped: BTreeMap<String, String> = [(
            "MY_HEADERS".to_owned(),
            parts.to_string_lossy().into_owned(),
        )]
        .into();
        let reach = ModelReach {
            env: &env,
            mapped: &mapped,
            folders: None,
        };
        let d = board_design(&kernel, &text, &file, &BoardLink::default(), reach).unwrap();
        assert_eq!(d.boxes, 2, "{:?}", d.messages);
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
            ..BoardLink::default()
        });
        assert_eq!(d.holes, 2);
        assert_eq!(
            feature_names(&d.state, ComponentUid::ROOT),
            // The drills before the thin bodies, which have the holes in
            // their outlines (mitcad#3006).
            [
                "Board outline",
                "Board",
                "Holes",
                "Drill",
                "Copper top",
                "Copper bottom",
                "Silkscreen top",
                // J1's reference (mitcad#2847).
                "Silkscreen bottom"
            ]
        );
        // Every text is drawn: no line about them.
        assert!(
            d.messages.iter().all(|m| !m.contains("text")),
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

    /// The lowest and highest corner of areas' outer loops.
    fn bounds(areas: &[Area]) -> [[f64; 2]; 2] {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for a in areas {
            let [l, h] = a.outer.bounds();
            for k in 0..2 {
                lo[k] = lo[k].min(l[k]);
                hi[k] = hi[k].max(h[k]);
            }
        }
        [lo, hi]
    }

    fn near_bounds(b: [[f64; 2]; 2], lo: [f64; 2], hi: [f64; 2]) -> bool {
        let close = |a: [f64; 2], b: [f64; 2]| (0..2).all(|k| (a[k] - b[k]).abs() < 1e-3);
        close(b[0], lo) && close(b[1], hi)
    }

    #[test]
    fn the_silkscreen_texts_are_drawn_where_the_file_places_them() {
        // The mock kernel's font: box letters 0.7 high (its capitals'
        // height, the top of its H), 0.1 to 0.6 wide, 0.7 apart; R with a
        // counter (mitcad#2847).
        let (kernel, _) = sample();
        let board = mitcad_pcb::parse_board(mitcad_pcb::SAMPLE_BOARD).unwrap();
        let mut fonts = Fonts::default();
        let top = fonts.layer_texts(&kernel, &board, "F.SilkS");
        // R1, R2 and SAMPLE: two, two and six letters.
        assert_eq!(top.len(), 10);
        // R2's reference about its anchor (30, 16.43), height 1 and pen
        // 0.15: its capitals 1.15 mm high (the height and the pen, as the
        // board program draws them), from 0.5298 mm below the anchor to
        // 0.6202 mm above it, where the board program's ink is
        // (mitcad#3141); 2.3 mm along the line, its letters' ink from 0.1
        // to 0.6 of their 0.7 advance.
        let r2: Vec<Area> = top
            .iter()
            .filter(|a| {
                let [lo, hi] = a.outer.bounds();
                lo[0] > 28.0 && hi[0] < 32.0 && lo[1] > 15.0 && hi[1] < 18.0
            })
            .cloned()
            .collect();
        assert_eq!(r2.len(), 2);
        let k = 1.15 / 0.7;
        let b = bounds(&r2);
        assert!(
            near_bounds(
                b,
                [30.0 - 1.15 + 0.1 * k, 15.900181],
                [30.0 + 1.15 - 0.1 * k, 17.050181]
            ),
            "{b:?}"
        );
        // The R's counter is a hole in it.
        assert_eq!(r2.iter().map(|a| a.holes.len()).sum::<usize>(), 1);
        // J1's reference on the bottom: turned 90 degrees and mirrored, so
        // its J lies above its 1 along the board's y.
        let bottom = fonts.layer_texts(&kernel, &board, "B.SilkS");
        assert_eq!(bottom.len(), 2);
        let b = bounds(&bottom);
        assert!(
            near_bounds(
                b,
                [11.709819, 12.0 - 1.15 + 0.1 * k],
                [12.859819, 12.0 + 1.15 - 0.1 * k]
            ),
            "{b:?}"
        );
        let j = bounds(&bottom[..1]);
        assert!(j[0][1] > 12.0, "{j:?}");
        assert!(fonts.messages(&board).is_empty());
    }

    #[test]
    fn texts_not_drawn_as_the_file_has_them_are_said() {
        let (kernel, _) = sample();
        // Without its project file a project's variable stays as written,
        // and is said.
        let board = mitcad_pcb::parse_board(mitcad_pcb::CONVENTIONS_BOARD).unwrap();
        let mut fonts = Fonts::default();
        // The text on the top copper is drawn with the copper.
        assert!(!fonts.layer_texts(&kernel, &board, "F.Cu").is_empty());
        assert!(fonts.messages(&board).is_empty());
        fonts.layer_texts(&kernel, &board, "F.SilkS");
        assert_eq!(
            fonts.messages(&board),
            [
                "texts naming a variable that neither the board file nor its project file gives \
                 are drawn as written: 1"
            ]
        );
        // With it beside the board, the knockout text, the text box and
        // the project's variable are all drawn: no line (mitcad#3141).
        let dir = crate::testing::unique_temp_dir("board-project");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("conventions.kicad_pcb");
        std::fs::write(
            dir.join("conventions.kicad_pro"),
            mitcad_pcb::CONVENTIONS_PROJECT,
        )
        .unwrap();
        let project = project_variables(&file).unwrap();
        assert!(project.contains(&("PROJECT_ONLY".to_owned(), "P7".to_owned())));
        let board = mitcad_pcb::parse_board_with(mitcad_pcb::CONVENTIONS_BOARD, &project).unwrap();
        let mut fonts = Fonts::default();
        let letters = fonts.layer_texts(&kernel, &board, "F.SilkS");
        let knockouts = fonts.layer_knockouts(&kernel, &board, "F.SilkS");
        assert_eq!(knockouts.len(), 1);
        // KNOCKOUT's eight letters cut out of its box.
        assert_eq!(knockouts[0].letters.len(), 8);
        assert!(
            fonts.messages(&board).is_empty(),
            "{:?}",
            fonts.messages(&board)
        );
        // The text box's border (four bands) and its letters are among the
        // silkscreen's areas: `In a box`, six letters in the mock font
        // (a space has none).
        let boxed = mitcad_pcb::text_box_areas(
            &board.text_boxes[0],
            &fonts.glyphs(&kernel, &board.text_boxes[0].text).unwrap(),
        );
        assert_eq!(boxed.len(), 6 + 4);
        assert!(boxed.iter().all(|a| letters.contains(a)));
        // A project file that cannot be read: none of its variables, and
        // it is not mistaken for none.
        std::fs::write(dir.join("conventions.kicad_pro"), "{ not json").unwrap();
        assert!(project_variables(&file).is_err());
        assert_eq!(
            project_variables(&dir.join("other.kicad_pcb")),
            Ok(Vec::new())
        );
        // A font the computer does not have: the default one, said.
        let mut text = board.texts[0].clone();
        text.face = Some("Missing Face".to_owned());
        let mut fonts = Fonts::default();
        assert!(fonts.glyphs(&kernel, &text).is_some());
        assert_eq!(
            fonts.messages(&board),
            ["texts in a font this computer does not have are drawn in the default font: 1"]
        );
    }

    #[test]
    fn a_knockout_text_is_cut_out_of_its_box_on_the_silkscreen() {
        // The conventions board with its project file beside it, its
        // silkscreen built (mitcad#3141): the knockout text's letters are
        // cut out of its box, one cut more than the same board makes
        // without the knockout, and no line says that a text is not drawn
        // or that an outline is missing.
        let dir = crate::testing::unique_temp_dir("board-knockout");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("conventions.kicad_pcb");
        std::fs::write(
            dir.join("conventions.kicad_pro"),
            mitcad_pcb::CONVENTIONS_PROJECT,
        )
        .unwrap();
        let options = BoardLink {
            holes: BoardHoles::None,
            copper: false,
            silkscreen: true,
            ..BoardLink::default()
        };
        let build = |text: &str| {
            let kernel = MockKernel::default();
            let d = board_design(&kernel, text, &file, &options, anywhere()).unwrap();
            let cuts = kernel.calls.borrow().get("cut").copied().unwrap_or(0);
            (d, cuts)
        };
        let (d, knocked) = build(mitcad_pcb::CONVENTIONS_BOARD);
        assert!(
            d.messages
                .iter()
                .all(|m| !m.contains("texts") && !m.contains("silkscreen")),
            "{:?}",
            d.messages
        );
        assert!(feature_names(&d.state, ComponentUid::ROOT).contains(&"Silkscreen top".to_owned()));
        let plain = mitcad_pcb::CONVENTIONS_BOARD
            .replace("(layer \"F.SilkS\" knockout)", "(layer \"F.SilkS\")");
        assert_ne!(plain, mitcad_pcb::CONVENTIONS_BOARD);
        let (_, without) = build(&plain);
        assert_eq!(knocked, without + 1);
    }

    #[test]
    fn a_bottom_component_s_own_coordinates_land_on_its_pads() {
        // The conventions board (mitcad#2847): a point of a component's own
        // coordinates lands where the file puts its pad, on the top (the
        // footprint turned 30 degrees) and on the bottom (turned 30 degrees
        // and over).
        let board = mitcad_pcb::parse_board(mitcad_pcb::CONVENTIONS_BOARD).unwrap();
        let fp = |r: &str| board.footprints.iter().find(|f| f.reference == r).unwrap();
        let center = |f: &Footprint| {
            let [lo, hi] = f.pads[0].copper[0].outer.bounds();
            [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
        };
        // U1's pad at (2, 0) of the file's footprint: (2, 0) in its own
        // coordinates too (y negated), on the board's top face.
        let u1 = fp("U1");
        let c = center(u1);
        let placed = placement(u1, board.thickness).apply_point([2.0, 0.0, 0.0]);
        assert!(near(placed, [c[0], c[1], 1.6]), "{placed:?} {c:?}");
        // U2's pad at (2, 1) of the file's footprint, written turned over:
        // the same in its own coordinates, on the bottom face.
        let u2 = fp("U2");
        let hole = u2.pads[0].drill.unwrap().center;
        let placed = placement(u2, board.thickness).apply_point([2.0, 1.0, 0.0]);
        assert!(near(placed, [hole[0], hole[1], 0.0]), "{placed:?} {hole:?}");
        // Its +z points down from the board.
        let up = placement(u2, board.thickness).apply_vector([0.0, 0.0, 1.0]);
        assert!(near(up, [0.0, 0.0, -1.0]));
    }

    #[test]
    fn a_model_turns_by_the_negatives_of_its_rotations_x_first() {
        // The conventions board's bottom model: offset (1, 2, 3), rotated
        // (90, 0, 90). Turned -90 degrees about x first, then -90 about z:
        // its z to x, its x to -y (the other order would take its z to y).
        let board = mitcad_pcb::parse_board(mitcad_pcb::CONVENTIONS_BOARD).unwrap();
        let u2 = board
            .footprints
            .iter()
            .find(|f| f.reference == "U2")
            .unwrap();
        let t = model_transform(&u2.models[0]);
        assert!(near(t.apply_point([0.0; 3]), [1.0, 2.0, 3.0]));
        assert!(near(t.apply_vector([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]));
        assert!(near(t.apply_vector([1.0, 0.0, 0.0]), [0.0, -1.0, 0.0]));
        assert!(near(t.apply_vector([0.0, 1.0, 0.0]), [0.0, 0.0, -1.0]));
    }

    #[test]
    fn a_layer_that_cannot_be_built_is_left_out_and_the_rest_kept() {
        // mitcad#3009: the top copper cannot be built; the board, all its
        // holes, its parts and the other layers stay, and a line says
        // which layer is left out and why.
        let all = BoardLink {
            holes: BoardHoles::All,
            copper: true,
            silkscreen: true,
            ..BoardLink::default()
        };
        let (kernel, file) = sample();
        kernel.extrude_fail_starts.borrow_mut().push(1.6);
        let d = board_design(&kernel, mitcad_pcb::SAMPLE_BOARD, &file, &all, anywhere()).unwrap();
        assert_eq!(
            feature_names(&d.state, ComponentUid::ROOT),
            [
                "Board outline",
                "Board",
                "Holes",
                "Drill",
                "Copper bottom",
                "Silkscreen top",
                // J1's reference (mitcad#2847).
                "Silkscreen bottom"
            ]
        );
        assert_eq!(d.holes, 5);
        assert_eq!((d.parts, d.boxes), (3, 2));
        assert_eq!(
            feature_names(&d.state, component(&d.state, "J1")),
            ["J1 model"]
        );
        assert_eq!(d.layers_left_out, ["copper_top"]);
        assert!(
            d.messages.contains(
                &"the copper of the board's top could not be built, so it is left out: the \
                  profile produced an invalid shape"
                    .to_owned()
            ),
            "{:?}",
            d.messages
        );
        // The top silkscreen instead: both sides' copper kept.
        let (kernel, file) = sample();
        kernel
            .extrude_fail_starts
            .borrow_mut()
            .push(1.6 + COPPER_THICKNESS);
        let d = board_design(&kernel, mitcad_pcb::SAMPLE_BOARD, &file, &all, anywhere()).unwrap();
        assert_eq!(
            feature_names(&d.state, ComponentUid::ROOT),
            [
                "Board outline",
                "Board",
                "Holes",
                "Drill",
                "Copper top",
                "Copper bottom",
                "Silkscreen bottom"
            ]
        );
        assert_eq!(d.layers_left_out, ["silkscreen_top"]);
        assert!(
            d.messages
                .iter()
                .any(|m| m.starts_with("the silkscreen of the board's top could not be built")),
            "{:?}",
            d.messages
        );
        // Nothing fails: no layer left out.
        assert!(design(all).layers_left_out.is_empty());
    }

    #[test]
    fn a_fill_with_holes_joined_by_cuts_is_a_region_with_its_holes() {
        // mitcad#3009: a fill whose outline joins its hole to it by a cut
        // of no width, as the file writes it, is given to the kernel as its
        // outer loop and a hole, not as one loop touching itself.
        let text = r#"(kicad_pcb (version 20240108)
  (gr_rect (start -5 -5) (end 15 15) (layer "Edge.Cuts"))
  (zone (net 1) (net_name "GND") (layer "F.Cu")
    (filled_polygon (layer "F.Cu")
      (pts (xy 0 0) (xy 10 0) (xy 10 10) (xy 0 10) (xy 0 5) (xy 4 5) (xy 4 6) (xy 6 6)
           (xy 6 4) (xy 4 4) (xy 4 5) (xy 0 5)))))"#;
        let board = mitcad_pcb::parse_board(text).unwrap();
        let top = mitcad_pcb::copper(&board, true);
        assert_eq!(top.len(), 1);
        let mut next = 1;
        let r = region(&top[0], &mut next).unwrap();
        let sizes: Vec<usize> = r.loops.iter().map(|l| l.segments.len()).collect();
        assert_eq!(sizes, [5, 5]);
        // Built with the copper on, as the board's top copper.
        let (kernel, file) = sample();
        let d = board_design(
            &kernel,
            text,
            &file,
            &BoardLink {
                holes: BoardHoles::All,
                copper: true,
                silkscreen: false,
                ..BoardLink::default()
            },
            anywhere(),
        )
        .unwrap();
        assert!(d.layers_left_out.is_empty());
        assert_eq!(
            feature_names(&d.state, ComponentUid::ROOT),
            ["Board outline", "Board", "Copper top"]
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

    /// The markings board (mitcad#3192) in a folder of its own, without
    /// R1's model file, built with `options`.
    fn markings(options: BoardLink) -> BoardDesign {
        let dir = crate::testing::unique_temp_dir("board-markings");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("markings.kicad_pcb");
        std::fs::write(&file, mitcad_pcb::MARKINGS_BOARD).unwrap();
        let kernel = MockKernel::default();
        board_design(
            &kernel,
            mitcad_pcb::MARKINGS_BOARD,
            &file,
            &options,
            anywhere(),
        )
        .unwrap()
    }

    /// The appearance of the one body of the root's feature `name`.
    fn look(d: &BoardDesign, name: &str) -> Option<String> {
        let f = d.state.features.iter().find(|f| f.name == name)?;
        d.state
            .body_attributes
            .get(&BodyUid::new(f.uid, 0))
            .and_then(|a| a.appearance.clone())
    }

    #[test]
    fn the_solder_mask_s_artwork_comes_in_with_the_silkscreen_and_logos_make_no_component() {
        // mitcad#3192: with the silkscreen, the artwork drawn on each
        // side's solder mask (a square and a text on the top, the logos'
        // ring, C and square on the bottom) is a body of its own on that
        // face, in its own look; the logos, only artwork, are no
        // components, while R1, whose model is missing, keeps its box.
        let d = markings(BoardLink {
            holes: BoardHoles::None,
            copper: false,
            silkscreen: true,
            ..BoardLink::default()
        });
        assert_eq!(
            feature_names(&d.state, ComponentUid::ROOT),
            [
                "Board outline",
                "Board",
                "Silkscreen top",
                "Silkscreen bottom",
                "Mask openings top",
                "Mask openings bottom"
            ]
        );
        assert!(d.layers_left_out.is_empty());
        assert_eq!(
            look(&d, "Silkscreen bottom").as_deref(),
            Some("paint_white")
        );
        assert_eq!(look(&d, "Mask openings top").as_deref(), Some(MASK_LOOK));
        assert_eq!(look(&d, "Mask openings bottom").as_deref(), Some(MASK_LOOK));
        let names: Vec<&str> = d
            .state
            .assembly
            .components
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(names, ["R1"]);
        assert_eq!((d.parts, d.boxes), (1, 1));
        assert_eq!(
            d.messages,
            ["R1: its 3D model's file is not found, so a box of its courtyard stands for it"]
        );
        // Without the silkscreen: neither the silkscreen nor the mask's
        // artwork, and still no logo components.
        let plain = markings(BoardLink {
            holes: BoardHoles::None,
            copper: false,
            silkscreen: false,
            ..BoardLink::default()
        });
        assert_eq!(
            feature_names(&plain.state, ComponentUid::ROOT),
            ["Board outline", "Board"]
        );
        assert_eq!(plain.parts, 1);
    }

    #[test]
    fn the_mask_s_texts_are_laid_out_and_hidden_labels_stay_hidden() {
        // The mock kernel's font: one area per letter. The top's mask has
        // OPEN, the bottom's LOGO1's C; the top's silkscreen MARK and R1
        // (not its hidden value), the bottom's BACK (not the logos'
        // hidden references).
        let kernel = MockKernel::default();
        let board = mitcad_pcb::parse_board(mitcad_pcb::MARKINGS_BOARD).unwrap();
        let mut fonts = Fonts::of_board(&board);
        assert_eq!(fonts.layer_texts(&kernel, &board, "F.Mask").len(), 4);
        let c = fonts.layer_texts(&kernel, &board, "B.Mask");
        assert_eq!(c.len(), 1);
        // The C in the middle of LOGO1's ring at (10, -10).
        let [lo, hi] = bounds(&c);
        assert!(
            lo[0] > 9.0 && hi[0] < 11.0 && lo[1] > -11.5 && hi[1] < -8.5,
            "{lo:?} {hi:?}"
        );
        assert_eq!(fonts.layer_texts(&kernel, &board, "F.SilkS").len(), 4 + 2);
        assert_eq!(fonts.layer_texts(&kernel, &board, "B.SilkS").len(), 4);
        assert!(fonts.messages(&board).is_empty());
    }

    #[test]
    fn a_text_s_font_embedded_in_the_board_comes_before_the_computer_s() {
        // The fonts board (mitcad#3192): BEAM in the font the file embeds,
        // HEM in one the mock kernel has (Mock Sans), MAB in one no
        // computer has.
        let kernel = MockKernel::default();
        let board = mitcad_pcb::parse_board(mitcad_pcb::FONTS_BOARD).unwrap();
        let mut fonts = Fonts::of_board(&board);
        assert_eq!(fonts.embedded.len(), 1);
        assert_eq!(fonts.embedded[0].family, "MitCad Embedded Test");
        assert!(!fonts.embedded[0].bold && !fonts.embedded[0].italic);
        // The embedded font's letters, not the kernel's: 0.6 em apart (the
        // mock kernel's are 0.7), its capitals 0.65 em high.
        let beam = fonts.glyphs(&kernel, &board.texts[0]).unwrap();
        assert!(kernel.calls.borrow().get("font_glyphs").is_none());
        assert_eq!(beam.glyphs.len(), 4);
        assert!(beam.glyphs.iter().all(|g| (g.advance - 0.6).abs() < 1e-9));
        assert!((beam.cap_height - 0.65).abs() < 1e-9, "{}", beam.cap_height);
        // B with its two counters, A with one.
        assert_eq!(beam.glyphs[0].contours.len(), 3);
        assert_eq!(beam.glyphs[2].contours.len(), 2);
        let hem = fonts.glyphs(&kernel, &board.texts[1]).unwrap();
        assert!(hem.glyphs.iter().all(|g| (g.advance - 0.7).abs() < 1e-9));
        fonts.glyphs(&kernel, &board.texts[2]).unwrap();
        // All three drawn, one letter an area; only MAB's font is said to
        // be missing.
        let mut fonts = Fonts::of_board(&board);
        let letters = fonts.layer_texts(&kernel, &board, "F.SilkS");
        assert_eq!(letters.len(), 4 + 3 + 3);
        assert_eq!(
            fonts.messages(&board),
            ["texts in a font this computer does not have are drawn in the default font: 1"]
        );
        // In the bundled single-line font none is missing: its strokes are
        // drawn with the text's pen.
        let bundled = mitcad_pcb::FONTS_BOARD.replacen(
            "No Such Face",
            crate::sketch::fonts::SINGLE_LINE_FONT,
            1,
        );
        let lines = mitcad_pcb::parse_board(&bundled).unwrap();
        let mut fonts = Fonts::of_board(&lines);
        assert!(fonts.glyphs(&kernel, &lines.texts[2]).unwrap().strokes);
        let drawn = fonts.layer_texts(&kernel, &lines, "F.SilkS");
        assert!(drawn.len() > 4 + 3 + 3, "{}", drawn.len());
        assert!(fonts.messages(&lines).is_empty());
        // BEAM laid out in it: its em 1.4 × 2 mm high, 4 × 0.6 em along the
        // line about x 20, from the B's ink at 0.06 em to the M's at 0.54 em
        // of the last advance; its capitals from its baseline, 0.83 mm
        // below the anchor (y -5), 0.65 em up.
        let em = 1.4 * 2.0;
        let start = 20.0 - 2.0 * 0.6 * em;
        let beam_areas: Vec<Area> = letters
            .iter()
            .filter(|a| a.outer.bounds()[1][1] > -7.0)
            .cloned()
            .collect();
        assert_eq!(beam_areas.len(), 4);
        let b = bounds(&beam_areas);
        assert!(
            near_bounds(
                b,
                [start + 0.06 * em, -5.83],
                [start + (1.8 + 0.54) * em, -5.83 + 0.65 * em]
            ),
            "{b:?}"
        );
        // A damaged copy: left out and said, its text drawn as one in a
        // font the computer does not have.
        let damaged = mitcad_pcb::FONTS_BOARD.replacen("|KLUv/", "|KLUw/", 1);
        let board = mitcad_pcb::parse_board(&damaged).unwrap();
        let mut fonts = Fonts::of_board(&board);
        assert!(fonts.embedded.is_empty());
        assert_eq!(fonts.layer_texts(&kernel, &board, "F.SilkS").len(), 10);
        assert_eq!(
            fonts.messages(&board),
            [
                "fonts embedded in the board file that cannot be read are left out, and their \
                 texts drawn in the computer's fonts: 1",
                "texts in a font this computer does not have are drawn in the default font: 2"
            ]
        );
    }

    // mitcad#3193: the stand-ins of footprints without a model and the
    // parts left out of the bill of materials, on the stand-ins board
    // (`core/pcb/testdata/stand_ins.kicad_pcb`, written for the tests).

    /// The stand-ins board in a folder of its own with R1's and C1's model
    /// files, which the mock kernel reads (C2's is not there).
    fn stand_ins_board() -> (MockKernel, PathBuf) {
        let dir = crate::testing::unique_temp_dir("board-stand-ins");
        std::fs::create_dir_all(dir.join("3d")).unwrap();
        let file = dir.join("stand_ins.kicad_pcb");
        std::fs::write(&file, mitcad_pcb::STAND_INS_BOARD).unwrap();
        let kernel = MockKernel::default();
        for (model, name) in [("Part.step", "Part"), ("Capacitor.step", "Capacitor")] {
            std::fs::write(dir.join("3d").join(model), "a model").unwrap();
            let path = format!("{}/3d/{model}", dir.to_string_lossy()).replace('\\', "/");
            kernel.files.borrow_mut().insert(
                path,
                vec![ImportBody {
                    name: Some(name.to_owned()),
                    color: None,
                    shape: MockShape::imported(name, 6),
                    face_colors: Vec::new(),
                }],
            );
        }
        (kernel, file)
    }

    fn stand_ins_design(kernel: &MockKernel, file: &Path, options: BoardLink) -> BoardDesign {
        board_design(
            kernel,
            mitcad_pcb::STAND_INS_BOARD,
            file,
            &options,
            anywhere(),
        )
        .unwrap()
    }

    fn component_names(state: &DocState) -> Vec<&str> {
        state
            .assembly
            .components
            .iter()
            .map(|c| c.name.as_str())
            .collect()
    }

    /// The entities of the sketch named `name`.
    fn sketch_named(state: &DocState, name: &str) -> Vec<crate::sketch::Entity> {
        let feature = state
            .features
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no feature {name}"));
        match &feature.def {
            FeatureDef::Sketch(sketch) => sketch.entities.clone(),
            other => panic!("{other:?}"),
        }
    }

    /// A sketch's lines and the extent of its points.
    fn lines_and_extent(entities: &[crate::sketch::Entity]) -> (usize, [[f64; 2]; 2]) {
        let lines = entities
            .iter()
            .filter(|e| matches!(e.kind, crate::sketch::EntityKind::Line { .. }))
            .count();
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for e in entities {
            if let crate::sketch::EntityKind::Point { at } = e.kind {
                for k in 0..2 {
                    lo[k] = lo[k].min(at[k]);
                    hi[k] = hi[k].max(at[k]);
                }
            }
        }
        (lines, [lo, hi])
    }

    fn near2(a: [f64; 2], b: [f64; 2]) -> bool {
        (0..2).all(|k| (a[k] - b[k]).abs() < 1e-6)
    }

    #[test]
    fn stand_ins_come_from_the_courtyard_then_the_fabrication_and_silkscreen_outlines_and_pads() {
        let (kernel, file) = stand_ins_board();
        let d = stand_ins_design(&kernel, &file, BoardLink::default());
        let s = &d.state;
        // The parts of the bill of materials; C1, C2 (left out of it) and
        // G1 (only of the board) are not.
        assert_eq!(
            component_names(s),
            ["U1", "U2", "U3", "U4", "H1", "H2", "R1"]
        );
        assert_eq!((d.parts, d.boxes), (7, 6));
        // U1's L-shaped courtyard keeps its shape: six lines, its inner
        // corner at its origin.
        let u1 = sketch_named(s, "U1 courtyard");
        let (lines, [lo, hi]) = lines_and_extent(&u1);
        assert_eq!(lines, 6);
        assert!(near2(lo, [-3.0, -2.0]) && near2(hi, [3.0, 2.0]));
        assert!(u1.iter().any(
            |e| matches!(e.kind, crate::sketch::EntityKind::Point { at } if near2(at, [0.0, 0.0]))
        ));
        assert_eq!(
            feature_names(s, component(s, "U1")),
            ["U1 courtyard", "U1 box"]
        );
        // Without a courtyard: the fabrication outline; without either, the
        // silkscreen's rectangle (not its pin marks).
        let (lines, [lo, hi]) = lines_and_extent(&sketch_named(s, "U2 fabrication outline"));
        assert_eq!(lines, 4);
        assert!(near2(lo, [-2.0, -1.0]) && near2(hi, [2.0, 1.0]));
        let (lines, [lo, hi]) = lines_and_extent(&sketch_named(s, "U3 silkscreen outline"));
        assert_eq!(lines, 4);
        assert!(near2(lo, [-3.0, -1.5]) && near2(hi, [3.0, 1.5]));
        // A courtyard that crosses itself gives way to the fabrication
        // outline.
        assert_eq!(
            feature_names(s, component(s, "U4")),
            ["U4 fabrication outline", "U4 box"]
        );
        // The slots: the pads' extent as their size and rotation make it,
        // 4 × 1.5 mm, not 4 × 4.
        let (_, [lo, hi]) = lines_and_extent(&sketch_named(s, "H1 pads"));
        assert!(
            near2(lo, [-2.0, -0.75]) && near2(hi, [2.0, 0.75]),
            "{lo:?} {hi:?}"
        );
        let (_, [lo, hi]) = lines_and_extent(&sketch_named(s, "H2 pads"));
        assert!(
            near2(lo, [0.25, -2.0]) && near2(hi, [1.75, 2.0]),
            "{lo:?} {hi:?}"
        );
        assert_eq!(feature_names(s, component(s, "R1")), ["R1 model"]);
        assert_eq!(
            d.messages,
            [
                "U1: it has no 3D model, so a box of its courtyard stands for it",
                "U2: it has no 3D model, so a box of its fabrication outline stands for it",
                "U3: it has no 3D model, so a box of its silkscreen outline stands for it",
                "U4: it has no 3D model, so a box of its fabrication outline stands for it",
                "H1: it has no 3D model, so a box of its pads' extent stands for it",
                "H2: it has no 3D model, so a box of its pads' extent stands for it",
            ]
        );
    }

    #[test]
    fn without_stand_ins_only_the_parts_with_models_come_in() {
        let (kernel, file) = stand_ins_board();
        let d = stand_ins_design(
            &kernel,
            &file,
            BoardLink {
                stand_ins: false,
                ..BoardLink::default()
            },
        );
        let s = &d.state;
        assert_eq!(component_names(s), ["R1"]);
        assert_eq!((d.parts, d.boxes), (1, 0));
        // R1 keeps the component and occurrence uids it has with the
        // stand-ins: the link follows the components by them, so read
        // again with other options it stays R1 (not a new `R1 (1)`).
        let occurrence = |state: &DocState| {
            let c = component(state, "R1");
            (c, state.assembly.occurrences_of(c).next().unwrap().uid)
        };
        let with = stand_ins_design(&kernel, &file, BoardLink::default());
        assert_eq!(occurrence(s), occurrence(&with.state));
        let both = stand_ins_design(
            &kernel,
            &file,
            BoardLink {
                bom_excluded: true,
                ..BoardLink::default()
            },
        );
        assert_eq!(occurrence(s), occurrence(&both.state));
        // The board and its two slots still come in.
        assert_eq!(d.holes, 2);
        assert_eq!(
            feature_names(s, ComponentUid::ROOT),
            ["Board outline", "Board", "Holes", "Drill"]
        );
        assert!(s.features.iter().all(|f| !f.name.ends_with(" box")));
        assert!(d.messages.contains(
            &"H1: it has no 3D model, and stand-ins are off, so it does not come in".to_owned()
        ));
        assert_eq!(d.messages.len(), 6, "{:?}", d.messages);
    }

    #[test]
    fn a_stand_in_that_does_not_make_a_solid_leaves_the_board_usable() {
        // The kernel cannot extrude any outline: no stand-in, each said in
        // words, the board and its parts with models as before.
        let (kernel, file) = stand_ins_board();
        kernel.extrude_fail_starts.borrow_mut().push(0.0);
        let d = stand_ins_design(&kernel, &file, BoardLink::default());
        assert_eq!(d.boxes, 0);
        assert_eq!(d.parts, 7);
        assert!(d.messages.contains(
            &"U1: it has no 3D model, and it has no courtyard, fabrication or silkscreen outline \
              or pads to make a box of, so it has no body"
                .to_owned()
        ));
        assert_eq!(
            feature_names(&d.state, component(&d.state, "R1")),
            ["R1 model"]
        );
    }

    #[test]
    fn parts_left_out_of_the_bill_of_materials_come_in_with_their_models_when_asked() {
        let (kernel, file) = stand_ins_board();
        for stand_ins in [true, false] {
            let d = stand_ins_design(
                &kernel,
                &file,
                BoardLink {
                    stand_ins,
                    bom_excluded: true,
                    ..BoardLink::default()
                },
            );
            let s = &d.state;
            let names = component_names(s);
            // C1 with its model; C2, whose model cannot be read, has no
            // stand-in even with stand-ins on; G1, only of the board, never.
            assert!(names.contains(&"C1"), "{names:?}");
            assert!(
                !names.contains(&"C2") && !names.contains(&"G1"),
                "{names:?}"
            );
            let c1 = component(s, "C1");
            assert_eq!(feature_names(s, c1), ["C1 model"]);
            assert!(
                d.messages.contains(
                    &"C2: its 3D model's file is not found, so this part left out of the bill of \
                  materials does not come in"
                        .to_owned()
                )
            );
            // On the bottom: turned over at the board's bottom face.
            let placed = s.assembly.occurrences_of(c1).next().unwrap().transform;
            assert!(near(placed.apply_point([0.0; 3]), [50.0, 10.0, 0.0]));
            assert!(near(placed.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, -1.0]));
            // Not counted in the bill of materials.
            let structure = s
                .properties
                .get(PropertyOwner::Component(c1), BOM_SET, BOM_STRUCTURE_KEY)
                .unwrap();
            assert_eq!(structure.value, PropertyValue::Text("Reference".to_owned()));
            assert_eq!(structure.source, Source::Pcb);
            // The parts of the bill of materials have no such value.
            let r1 = PropertyOwner::Component(component(s, "R1"));
            assert!(s.properties.get(r1, BOM_SET, BOM_STRUCTURE_KEY).is_none());
        }
        // Off (the default): C1 stays out, with or without stand-ins.
        for stand_ins in [true, false] {
            let d = stand_ins_design(
                &kernel,
                &file,
                BoardLink {
                    stand_ins,
                    ..BoardLink::default()
                },
            );
            assert!(!component_names(&d.state).contains(&"C1"));
        }
        // The link's digest covers C1's model only when it comes in.
        let board = mitcad_pcb::parse_board(mitcad_pcb::STAND_INS_BOARD).unwrap();
        let dir = file.parent().unwrap();
        let models = |options: BoardLink| board_models(&board, dir, &anywhere(), &options);
        assert_eq!(
            models(BoardLink::default()),
            [dir.join("3d").join("Part.step")]
        );
        assert_eq!(
            models(BoardLink {
                bom_excluded: true,
                ..BoardLink::default()
            }),
            [
                dir.join("3d").join("Part.step"),
                dir.join("3d").join("Capacitor.step")
            ]
        );
    }
}
