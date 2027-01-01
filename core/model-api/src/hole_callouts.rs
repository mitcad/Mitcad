// SPDX-License-Identifier: MIT
//! Hole callouts on the model (mitcad#902; `annotations.rs`, reference/drawing-annotations.md
//! "Hole callouts"): an annotation of the kind `hole_callout` on a hole's
//! round face or edge, whose text comes from the feature that made the
//! hole, written by the exported drawing's engine
//! (`mitcad_model_drawing::compose::hole_callout`) in ISO 129-1's symbols:
//! the count of the feature's holes (`4x`), with the copies patterns and
//! mirrors made of them on the body (mitcad#6706), the thread of a tapped
//! hole or `Ø` and the drill's diameter, `THRU` or `↧` and the depth, then
//! the counterbore (`⌴ Ø11 ↧ 6.8`) or countersink (`⌵ Ø12 × 90°`). A copy
//! that a pattern made in another size, with stepped parameters or with a
//! table's row has its own sizes (mitcad#6723, mitcad#6730, `mitcad_model`'s
//! `document/copied_holes.rs`), and so has one whose body was scaled after it
//! (mitcad#7249, `mitcad_model`'s `body_history.rs`): its thread the size the
//! `threads` query lists there. It is worked out whenever the annotations
//! are asked for, so it follows the hole's size, depth and thread. A round face of a thread feature gives the
//! thread; a face of a shaft spline its designation (mitcad#2646); a face
//! of a shaft groove its designation, width and bottom diameter or depth
//! (mitcad#6397); any other round face or edge its diameter. The wall of a hole
//! in a sheet that was built again is read by either of its names
//! (mitcad#7790, `mitcad_model`'s `document/threads/picked_walls.rs`).

use mitcad_vec3::{add_scaled, cross, dot, sub, unit};

use super::analysis::MeasuredPicks;
use super::measurements::across;
use super::prelude::*;
use mitcad_model::copied_faces::copied;
use mitcad_model::datum::{SurfaceGeometry, Vec3};
use mitcad_model::features::frame_plate::PlateKind;
use mitcad_model::features::{
    FeatureDef, HoleDef, HoleExtent, HoleKind, ThreadData, ThreadSize,
    hole::{hole_face, scaled_thread_size},
    thread::CustomSize,
    thread_table::NO_CLASS,
};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::ParamId;
use mitcad_model::topo::{FaceName, RoleKey};
use mitcad_model::{
    AnnotationFormat, BodyStretch, Document, FeatureStatus, MeasureKind, MeasurePick, Tolerance,
};
use mitcad_model_drawing::RoundHole;
use mitcad_model_drawing::Units;
use mitcad_model_drawing::annotate::BodyGeometry;
use mitcad_model_drawing::hole_words::{HoleCircle, HoleWords};
use mitcad_model_drawing::internal::{CalloutStyle, HoleInput, hole_callout};

/// The faces a pick names: its face, or the two an edge lies between.
fn picked_faces(pick: &MeasurePick) -> Vec<FaceName> {
    match (&pick.face, &pick.edge) {
        (Some(face), _) => vec![face.clone()],
        (None, Some(edge)) => edge.faces().to_vec(),
        _ => Vec::new(),
    }
}

/// One hole of a hole feature on a body (mitcad#6706): the feature, the
/// hole's index and the copies it is, outermost first, each by the feature
/// that copied it and the copy's role (`inst2`); none for the hole the
/// feature itself made.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HoleName {
    feature: FeatureUid,
    index: usize,
    copies: Vec<(FeatureUid, String)>,
}

impl HoleName {
    /// Its drilled wall as the hole feature names it.
    fn own_wall(&self) -> FaceName {
        hole_face(self.feature, self.index, "wall")
    }

    /// Its wall by the name it has as this copy
    /// (`F4:inst2(F3:hole0.wall)`).
    fn wall(&self) -> FaceName {
        self.part("wall")
    }

    /// Its face `part` (`wall`, `cbore_wall`, `csink`) by the name it has as
    /// this copy.
    fn part(&self, part: &str) -> FaceName {
        self.copies.iter().rev().fold(
            hole_face(self.feature, self.index, part),
            |face, (copier, role)| {
                FaceName::new(*copier, role, Some(RoleKey::Face(Box::new(face))))
            },
        )
    }
}

/// A hole's face (`F5:hole2.wall`, `F5:hole2.cbore_wall`): which hole's,
/// and whether it is its drilled wall.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HoleFace {
    hole: HoleName,
    wall: bool,
}

impl HoleFace {
    /// The hole a face is part of, also through the names of the faces made
    /// from it (a thread cut into a copy's wall is that copy's).
    fn of(face: &FaceName) -> Option<Self> {
        let mut copies = Vec::new();
        let mut own = true;
        let mut at = face;
        loop {
            if let Some((index, part)) = at
                .role
                .strip_prefix("hole")
                .and_then(|rest| rest.split_once('.'))
                .and_then(|(digits, part)| Some((digits.parse::<usize>().ok()?, part)))
            {
                return Some(Self {
                    hole: HoleName {
                        feature: at.feature,
                        index,
                        copies,
                    },
                    wall: own && part == "wall",
                });
            }
            let Some(RoleKey::Face(inner)) = &at.key else {
                return None;
            };
            if copied(at).is_some() {
                copies.push((at.feature, at.role.clone()));
            } else {
                own = false;
            }
            at = inner;
        }
    }
}

/// A hole as its body has it.
struct BodyHole {
    name: HoleName,
    /// A point of its axis and the axis's direction, from the best of its
    /// round faces: its wall, else another cylinder, else a cone. A modeled
    /// thread with a radial clearance takes the whole wall, but its flat
    /// crests and roots are cylinders about the hole's axis, named after
    /// the wall (`F3:thread(F3:hole0.wall)#7`), and copies and moves of the
    /// body take them along (mitcad#7032). None where no round face is left
    /// (a thread with rounded crests and roots, right through).
    axis: Option<(Vec3, Vec3)>,
    /// How good the face `axis` is from is, 0 the best.
    rank: u8,
    /// Its drilled wall's name and radius, where it is a cylinder.
    wall: Option<(FaceName, f64)>,
}

/// The holes of hole feature `uid` that are on a body, copies too: those
/// with a round face left there, each once whatever pieces its faces are in.
fn holes_on(geometry: &BodyGeometry, uid: FeatureUid) -> Vec<BodyHole> {
    let mut holes: Vec<BodyHole> = Vec::new();
    let mut add = |names: &[FaceName], cylinder: Option<f64>, axis: Option<(Vec3, Vec3)>| {
        let Some((face, part)) = names.iter().find_map(|name| {
            HoleFace::of(name)
                .filter(|part| part.hole.feature == uid)
                .map(|part| (name, part))
        }) else {
            return;
        };
        let at = match holes.iter().position(|h| h.name == part.hole) {
            Some(at) => at,
            None => {
                holes.push(BodyHole {
                    name: part.hole,
                    axis: None,
                    rank: u8::MAX,
                    wall: None,
                });
                holes.len() - 1
            }
        };
        let hole = &mut holes[at];
        let rank = match cylinder {
            Some(_) if part.wall => 0,
            Some(_) => 1,
            None => 2,
        };
        if axis.is_some() && rank < hole.rank {
            hole.axis = axis;
            hole.rank = rank;
        }
        if let Some(radius) = cylinder
            && part.wall
            && hole.wall.is_none()
        {
            // The whole wall, whatever pieces a split made of it.
            let mut wall = face.clone();
            wall.split.clear();
            hole.wall = Some((wall, radius));
        }
    };
    for face in &geometry.cylinders {
        add(
            &face.names,
            Some(face.radius),
            Some((face.origin, face.axis)),
        );
    }
    for face in &geometry.curved {
        let axis = match &face.surface {
            SurfaceGeometry::Cone { origin, axis, .. } => Some((*origin, *axis)),
            _ => None,
        };
        add(&face.names, None, axis);
    }
    holes
}

/// The circle through the holes' centers, seen along the first one's axis;
/// None where their axes are not parallel or one is not known.
fn circle_of(holes: &[&BodyHole]) -> Option<HoleCircle> {
    const PARALLEL: f64 = 1e-6;
    let (origin, axis) = holes.first()?.axis?;
    let axis = unit(axis)?;
    let x = across(axis);
    let y = cross(axis, x);
    let centers = holes
        .iter()
        .map(|hole| {
            let (at, along) = hole.axis?;
            let off = cross(unit(along)?, axis);
            let from = sub(at, origin);
            (dot(off, off).sqrt() <= PARALLEL).then(|| [dot(from, x), dot(from, y)])
        })
        .collect::<Option<Vec<_>>>()?;
    HoleCircle::through(&centers)
}

/// Whether a pattern builds its copies with parameters at stepped values,
/// or a table's rows' (mitcad#6730), so that a copy of a hole may be of
/// another size than the hole.
fn steps_parameters(def: &FeatureDef) -> bool {
    match def {
        FeatureDef::RectangularPattern(p) => std::iter::once(&p.direction1)
            .chain(&p.direction2)
            .chain(&p.direction3)
            .any(|d| !d.param_steps.is_empty()),
        FeatureDef::CircularPattern(p) => {
            !p.param_steps.is_empty() || p.axis2.as_ref().is_some_and(|a| !a.param_steps.is_empty())
        }
        FeatureDef::PathPattern(p) => !p.param_steps.is_empty(),
        FeatureDef::TablePattern(p) => !p.variables.is_empty(),
        _ => false,
    }
}

/// Whether two holes have the same sizes, but for their rounding.
fn same_sizes(a: &HoleInput, b: &HoleInput) -> bool {
    const SAME: f64 = 1e-6;
    let near = |a: f64, b: f64| (a - b).abs() <= SAME;
    let pair = |a: Option<(f64, f64)>, b: Option<(f64, f64)>| match (a, b) {
        (Some(a), Some(b)) => near(a.0, b.0) && near(a.1, b.1),
        (None, None) => true,
        _ => false,
    };
    near(a.hole.diameter, b.hole.diameter)
        && near(a.hole.depth, b.hole.depth)
        && pair(a.hole.counterbore, b.hole.counterbore)
        && pair(a.hole.countersink, b.hole.countersink)
        && a.thread == b.thread
        && pair(
            a.thread_depth.map(|d| (d, 0.0)),
            b.thread_depth.map(|d| (d, 0.0)),
        )
}

/// How far from 1 a copy's factor is taken as no scale: a rigid motion's
/// rounding.
const UNSCALED: f64 = 1e-9;

/// The size and starts of a thread: a custom one's of its parameters'
/// values (`value`), else the table's. `own_profile`: the thread gives its
/// profile's diameters (mitcad#7288).
fn thread_data(
    size: &ThreadSize,
    custom: Option<&CustomSize>,
    own_profile: bool,
    starts: Option<ParamId>,
    value: &dyn Fn(ParamId) -> Option<f64>,
) -> Option<(ThreadData, u32)> {
    // (A custom one's on its basis, named by its designation, mitcad#4503.)
    let data = match custom {
        Some(c) => c
            .data_for(value(c.major)?, value(c.pitch)?, own_profile)
            .ok()?,
        None => size.data().ok()?,
    };
    let starts = starts
        .and_then(value)
        .map_or(data.starts, |n| n.round().max(1.0) as u32);
    Some((data, starts))
}

/// A thread's designation as a callout writes it: `M6x1 - 6H`, a
/// left-handed one's `LH` after it, a multi-start one's starts
/// (`10x3 2 STARTS`). A custom thread's designation is its own when it has
/// one (`M10x0.5 - 6H LH`, mitcad#4503), else its numerical one
/// (`10x0.5 - 6H`). A size of a standard without classes is its designation
/// alone (`Rp 1/2`, `1/2-14 NPT`; mitcad#6297).
fn thread_words(size: &ThreadSize, data: &ThreadData, starts: u32) -> String {
    let mut words = data.designation.clone();
    if let Some(class) = size
        .class
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty() && *c != NO_CLASS)
    {
        words.push_str(&format!(" - {class}"));
    }
    if !size.right_handed {
        words.push_str(" LH");
    }
    if starts > 1 {
        words.push_str(&format!(" {starts} STARTS"));
    }
    words
}

/// A hole's diameter with its tolerance, as an annotation writes them
/// (mitcad#8219).
fn toleranced_diameter(diameter: f64, tolerance: &Tolerance, units: Units) -> String {
    super::annotations::value_text(
        MeasureKind::Diameter,
        &AnnotationFormat::default(),
        Some(tolerance),
        diameter,
        super::annotations::Units::of_sheet(units),
    )
    .0
    .text
}

/// A hole callout as the sizes it stands for (mitcad#7236: a file has
/// each as a dimension), with the faces they are of.
pub(super) struct CalloutSizes {
    /// How many holes it is of.
    pub(super) count: usize,
    pub(super) sizes: HoleInput,
    pub(super) wall: FaceName,
    pub(super) counterbore: FaceName,
    pub(super) countersink: FaceName,
    /// The diameter's own tolerance (mitcad#8219).
    pub(super) tolerance: Option<Tolerance>,
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777).
pub(super) trait HoleCalloutsOps<K: Kernel> {
    /// A hole callout's lines for its pick (`picks` as measured), in
    /// `units`; why there are none when the pick is no round face or edge.
    fn hole_callout_lines(
        &self,
        pick: &MeasurePick,
        picks: &MeasuredPicks,
        units: Units,
    ) -> Result<Vec<String>, String> {
        self.hole_callout_words(pick, picks, units)
            .map(|words| words.lines)
    }

    /// The same with what a drawing's callout writes besides them
    /// (mitcad#6706): the count apart from the hole's own lines, and the
    /// circle its holes lie on.
    fn hole_callout_words(
        &self,
        pick: &MeasurePick,
        picks: &MeasuredPicks,
        units: Units,
    ) -> Result<HoleWords, String>;

    /// The sizes a hole callout stands for, of a hole feature's hole
    /// (mitcad#7236); none for the callout of another round face.
    fn hole_callout_sizes(&self, pick: &MeasurePick) -> Option<CalloutSizes>;

    /// The diameter of a hole of a hole feature in words with the tolerance
    /// the feature gives it (mitcad#8219, `Ø6.6 ±0.1`): of the hole whose
    /// wall is `face`, `diameter` wide. None without one, and for a copy
    /// scaled to another diameter than the one it is of.
    fn hole_size_words(&self, face: &FaceName, diameter: f64, units: Units) -> Option<String>;

    /// Where a hole callout's arrow points (mitcad#902): on the rim of the
    /// round face picked at the end of it towards `toward` (the side the
    /// annotation is seen from; the higher end along the axis without
    /// one), at the point of the rim nearest `at` (where the hole was
    /// clicked); none when the pick is no round face the kernel knows.
    fn hole_callout_anchor(
        &self,
        pick: &MeasurePick,
        at: Option<Vec3>,
        toward: Option<Vec3>,
    ) -> Option<Vec3>;
}

/// The document's methods used only in this module.
trait HoleCalloutsLocal<K: Kernel> {
    fn param_value(&self, id: ParamId) -> Option<f64>;

    /// The sizes of hole `picked` of a hole feature, a copy's its own
    /// (mitcad#6723).
    fn hole_input(
        &self,
        def: &HoleDef,
        picked: &HoleName,
        pick: &MeasurePick,
    ) -> Result<HoleInput, String>;

    /// The tolerance of hole `picked`'s diameter (mitcad#8219), where it is
    /// as wide as the diameter that has it (a stepped copy's its own); none
    /// for one a pattern or its body scaled.
    fn diameter_tolerance(
        &self,
        def: &HoleDef,
        picked: &HoleName,
        diameter: f64,
    ) -> Option<Tolerance>;

    /// The callout of hole `picked` of a hole feature.
    fn hole_feature_words(
        &self,
        def: &HoleDef,
        picked: &HoleName,
        pick: &MeasurePick,
        units: Units,
    ) -> Result<HoleWords, String>;

    /// How many holes the callout of `picked` stands for, and the circle
    /// they lie on (mitcad#6706): the feature's holes, or where patterns,
    /// mirrors or moves copied them, every hole of it on the pick's body,
    /// copies of copies too, of the size of the one picked (`sizes`).
    fn holes_alike(
        &self,
        def: &HoleDef,
        picked: &HoleName,
        sizes: &HoleInput,
        pick: &MeasurePick,
    ) -> Result<(usize, Option<HoleCircle>), String>;

    /// How much wider than its feature gives it a hole is on `body`: by its
    /// copies' scales and those of the body.
    fn hole_scale(&self, hole: &HoleName, body: Option<BodyUid>) -> f64;

    /// How much wider and longer the scales of its bodies made a hole of a
    /// hole feature on `body`; None where they left it not round.
    fn hole_stretch(&self, hole: &HoleName, body: Option<BodyUid>) -> Option<BodyStretch>;

    /// The length of the wall `face` on the pick's body: as the hole
    /// measured it before its thread took all or a part of it
    /// ([`Document::threaded_bores`], mitcad#7246), else as the kernel
    /// measures it.
    fn wall_length(&self, pick: &MeasurePick, face: &FaceName) -> Option<f64>;

    /// The direction of the axis of a hole as its feature made it.
    fn hole_axis(&self, hole: &HoleName) -> Option<Vec3>;
}

impl<K: Kernel> HoleCalloutsLocal<K> for Document<K> {
    fn param_value(&self, id: ParamId) -> Option<f64> {
        self.parameters().value(id)
    }

    fn wall_length(&self, pick: &MeasurePick, face: &FaceName) -> Option<f64> {
        let body = pick.body?;
        let shape = self.body_shape(body)?;
        self.threaded_bores(body)
            .into_iter()
            .find(|bore| bore.wall == *face)
            .map(|bore| bore.cylinder)
            .or_else(|| self.kernel().face_cylinder(shape, face).ok())
            .or_else(|| {
                // (By the name it was picked by in a sheet built again.)
                let picked = picked_faces(pick);
                let mut picked = picked.iter();
                let wall = picked.find(|picked| self.wall_as_cut(body, picked) == *face)?;
                self.kernel().face_cylinder(shape, wall).ok()
            })
            .map(|c| c.length)
    }

    fn hole_axis(&self, hole: &HoleName) -> Option<Vec3> {
        self.axis_as_made(hole.feature, &hole.own_wall())
    }

    fn hole_scale(&self, hole: &HoleName, body: Option<BodyUid>) -> f64 {
        let copied: f64 = hole
            .copies
            .iter()
            .map(|(copier, role)| self.copy_scale(*copier, role).unwrap_or(1.0))
            .product();
        copied * self.hole_stretch(hole, body).map_or(1.0, |s| s.across)
    }

    fn hole_stretch(&self, hole: &HoleName, body: Option<BodyUid>) -> Option<BodyStretch> {
        match body {
            Some(body) => self.stretch_since(hole.feature, body, &hole.copies, &hole.own_wall()),
            None => Some(BodyStretch::NONE),
        }
    }

    fn holes_alike(
        &self,
        def: &HoleDef,
        picked: &HoleName,
        sizes: &HoleInput,
        pick: &MeasurePick,
    ) -> Result<(usize, Option<HoleCircle>), String> {
        // Lengths and factors of one size, but for their rounding.
        const SAME: f64 = 1e-6;
        // A hole on every point of its sketch (mitcad#4777): its points.
        let own = def.count_with(
            |sketch| match self.feature(sketch).map(|entry| &entry.def) {
                Some(FeatureDef::Sketch(def)) => Some(def),
                _ => None,
            },
        );
        let Some(body) = pick.body else {
            return Ok((own, None));
        };
        let geometry = self.body_geometry(body)?;
        let holes = holes_on(&geometry, picked.feature);
        let Some(this) = holes.iter().find(|h| h.name == *picked) else {
            return Ok((own, None));
        };
        // A copy built with stepped parameters or a row's may be as wide
        // but not as deep: its wall is measured too. Nor need its
        // counterbore, countersink or thread be the picked one's.
        let stepped = holes
            .iter()
            .flat_map(|h| &h.name.copies)
            .filter_map(|(copier, _)| self.feature(*copier))
            .any(|entry| steps_parameters(&entry.def));
        let depths = stepped && matches!(def.extent, HoleExtent::Distance { .. });
        let same = |hole: &BodyHole| {
            !stepped
                || self
                    .hole_input(def, &hole.name, pick)
                    .is_ok_and(|other| same_sizes(sizes, &other))
        };
        let depth = |hole: &BodyHole| {
            let shape = self.body_shape(body).filter(|_| depths)?;
            let (wall, _) = hole.wall.as_ref()?;
            let wall = self.kernel().face_cylinder(shape, wall).ok()?;
            Some(wall.length)
        };
        let differ =
            |a: Option<f64>, b: Option<f64>| a.zip(b).is_some_and(|(a, b)| (a - b).abs() > SAME);
        let radius = |hole: &BodyHole| hole.wall.as_ref().map(|(_, radius)| *radius);
        let (scale, deep) = (self.hole_scale(picked, Some(body)), depth(this));
        let alike: Vec<&BodyHole> = holes
            .iter()
            .filter(|hole| {
                (self.hole_scale(&hole.name, Some(body)) - scale).abs() <= SAME
                    && !differ(radius(hole), radius(this))
                    && !differ(depth(hole), deep)
                    && same(hole)
            })
            .collect();
        let copies = holes.iter().any(|h| !h.name.copies.is_empty());
        let count = if copies { alike.len() } else { own };
        Ok((count, circle_of(&alike)))
    }

    fn hole_input(
        &self,
        def: &HoleDef,
        picked: &HoleName,
        pick: &MeasurePick,
    ) -> Result<HoleInput, String> {
        let missing = || "the hole's size is not known".to_owned();
        // A press-fit hole (mitcad#1517) is not round: its flats or crush
        // ribs are dimensioned as they are.
        if def.press_fit.is_some() {
            return Err(
                "a press-fit hole is not round: dimension its flats or its ribs' tips".to_owned(),
            );
        }
        // A pattern's copy as the pattern built it (mitcad#6723): with the
        // values it steps or its row sets, its diameters times a Size per
        // Step's factor; then what the finished hole was scaled by, across
        // and along it, by the pattern and with its body (mitcad#7249).
        let copy = self.copied_hole(picked.feature, &picked.copies);
        let value = |id: ParamId| copy.values().unwrap_or(self.parameters()).value(id);
        let sized = |id: ParamId| value(id).ok_or_else(missing);
        let (copied_across, copied_along) = copy
            .stretch(|| self.hole_axis(picked))
            .ok_or_else(missing)?;
        let since = self.hole_stretch(picked, pick.body).ok_or_else(missing)?;
        let (across, along) = (copied_across * since.across, copied_along * since.along);
        let wide = copy.factor() * across;
        // Its thread: the size the bore was drilled for, and the one it is
        // listed with, none where its series has no size that small.
        let thread = def.thread.as_ref().and_then(|t| {
            let custom = t.custom.as_ref();
            let (data, starts) = thread_data(&t.size(), custom, false, t.starts, &value)?;
            let resized = |factor: f64| {
                if (factor - 1.0).abs() <= UNSCALED {
                    Some(data.clone())
                } else {
                    scaled_thread_size(t.standard, custom, &data, factor).ok()
                }
            };
            let listed = resized(copy.factor() * copied_across * since.size_factor());
            Some((t, resized(copy.factor())?.minor, listed, starts))
        });
        // A tapped hole's bore is its thread's minor diameter (a taper
        // pipe thread's the hole's own, the tap drill).
        let diameter = match &thread {
            Some((t, bore, _, _)) if !t.tapers() => bore * across,
            _ => sized(def.diameter)? * wide,
        };
        let (through, depth) = match &def.extent {
            HoleExtent::ThroughAll => (true, 0.0),
            HoleExtent::Distance { depth } => (false, sized(*depth)? * along),
            // The copy's own wall; for one of the hole's sizes whose wall is
            // not found by its name, the hole's.
            HoleExtent::ToObject { .. } | HoleExtent::ToNext => (
                false,
                self.wall_length(pick, &picked.wall())
                    .or_else(|| match copy.is_alike() && since == BodyStretch::NONE {
                        true => self.wall_length(pick, &picked.own_wall()),
                        false => None,
                    })
                    .ok_or_else(missing)?,
            ),
        };
        let mut hole = RoundHole {
            face: None,
            opening: [0.0; 3],
            direction: [0.0, 0.0, -1.0],
            diameter,
            through,
            depth,
            counterbore: None,
            countersink: None,
        };
        match &def.kind {
            // A nut pocket (mitcad#1518) is not round: the callout gives
            // the bore, the pocket is dimensioned across its flats.
            HoleKind::Simple | HoleKind::NutPocket { .. } => {}
            HoleKind::Counterbore { diameter, depth }
            | HoleKind::Counterdrill {
                diameter, depth, ..
            } => {
                hole.counterbore = Some((sized(*diameter)? * wide, sized(*depth)? * along));
            }
            HoleKind::Countersink { diameter, angle } => {
                let mut angle = sized(*angle)?;
                // (Scaled more across than along, the cone opens wider.)
                if across != along {
                    angle = 2.0 * ((angle / 2.0).tan() * across / along).atan();
                }
                hole.countersink = Some((sized(*diameter)? * wide, angle));
            }
        }
        // A thread along part of the wall: its length and where it starts.
        let thread_depth = thread.as_ref().and_then(|(t, _, _, _)| {
            let length = value(t.length?)?;
            Some((t.offset.and_then(value).unwrap_or(0.0) + length) * along)
        });
        Ok(HoleInput {
            hole,
            thread: thread.as_ref().and_then(|(t, _, data, starts)| {
                Some(thread_words(&t.size(), data.as_ref()?, *starts))
            }),
            thread_depth,
            size_words: None,
        })
    }

    fn diameter_tolerance(
        &self,
        def: &HoleDef,
        picked: &HoleName,
        diameter: f64,
    ) -> Option<Tolerance> {
        const SAME: f64 = 1e-6;
        let tolerance = def.diameter_tolerance.as_ref()?;
        let copy = self.copied_hole(picked.feature, &picked.copies);
        let own = copy
            .values()
            .unwrap_or(self.parameters())
            .value(def.diameter)?;
        ((own - diameter).abs() <= SAME).then(|| tolerance.clone())
    }

    fn hole_feature_words(
        &self,
        def: &HoleDef,
        picked: &HoleName,
        pick: &MeasurePick,
        units: Units,
    ) -> Result<HoleWords, String> {
        let mut input = self.hole_input(def, picked, pick)?;
        let (count, circle) = self.holes_alike(def, picked, &input, pick)?;
        input.size_words = self
            .diameter_tolerance(def, picked, input.hole.diameter)
            .map(|tolerance| toleranced_diameter(input.hole.diameter, &tolerance, units));
        let lines = |count: usize| {
            hole_callout(
                &input,
                count,
                input.thread_depth,
                units,
                CalloutStyle::Symbols,
            )
        };
        Ok(HoleWords {
            count,
            lines: lines(count),
            specification: lines(1),
            circle,
        })
    }
}

impl<K: Kernel> HoleCalloutsOps<K> for Document<K> {
    fn hole_callout_words(
        &self,
        pick: &MeasurePick,
        picks: &MeasuredPicks,
        units: Units,
    ) -> Result<HoleWords, String> {
        let pick = &self.pick_named_now(pick);
        let faces = picked_faces(pick);
        if faces.is_empty() || pick.body.is_none() {
            return Err("a hole callout points at a hole: its round face or edge".to_owned());
        }
        // A hole of a hole feature, also by the name its wall has in a sheet
        // built again (mitcad#7790).
        for face in &faces {
            let hole = HoleFace::of(face).or_else(|| {
                let wall = self.wall_as_cut(pick.body?, face);
                HoleFace::of(&wall).filter(|_| wall != *face)
            });
            let Some(HoleFace { hole, .. }) = hole else {
                continue;
            };
            let Some(entry) = self.feature(hole.feature) else {
                continue;
            };
            if let FeatureDef::Hole(def) = &entry.def {
                if self.status(hole.feature) != Some(&FeatureStatus::Ok) {
                    return Err(format!("{} is not built", entry.name));
                }
                return self.hole_feature_words(def, &hole, pick, units);
            }
        }
        // A round hole of a frame plate (mitcad#7286): all of them, and the
        // bolts' holes it has in its members.
        for face in &faces {
            let Some(entry) = self.feature(face.feature) else {
                continue;
            };
            let (plate, cut) = match &entry.def {
                FeatureDef::FramePlate(_) => (entry.uid, false),
                FeatureDef::PlateCut(def) if def.holes => (def.plate, true),
                _ => continue,
            };
            let radius = picks
                .single
                .as_ref()
                .and_then(|m| m.circle)
                .map(|c| c.radius)
                .or_else(|| {
                    let shape = self.body_shape(pick.body?)?;
                    let round = self.kernel().face_cylinder(shape, face).ok()?;
                    round.internal.then_some(round.radius)
                });
            let Some(at) = self
                .frame_plates()
                .iter()
                .find(|p| p.feature == plate)
                .and_then(|p| self.frame_plate_at(p))
            else {
                continue;
            };
            let alike = |hole: &&mitcad_model::features::frame_plate::PlateHole| {
                hole.slot.is_none()
                    && radius.is_some_and(|r| (2.0 * r - hole.diameter).abs() < 1e-6)
            };
            let holes = at.shape.holes.iter().filter(alike).count();
            // A splice plate's holes are shared between its two members.
            let count = if cut && at.values.kind == PlateKind::Splice {
                holes / 2
            } else {
                holes
            };
            if let Some(hole) = at.shape.holes.first()
                && count > 0
            {
                let input = HoleInput {
                    hole: RoundHole {
                        face: None,
                        opening: [0.0; 3],
                        direction: [0.0, 0.0, -1.0],
                        diameter: hole.diameter,
                        through: true,
                        depth: 0.0,
                        counterbore: None,
                        countersink: None,
                    },
                    thread: None,
                    thread_depth: None,
                    size_words: None,
                };
                let lines = |count| hole_callout(&input, count, None, units, CalloutStyle::Symbols);
                return Ok(HoleWords {
                    count,
                    lines: lines(count),
                    specification: lines(1),
                    circle: None,
                });
            }
        }
        // A face of a thread feature, on its body or on one that was joined
        // to it since (mitcad#7252), by either of the names a cut's wall in a
        // sheet has (mitcad#7790).
        let threads = pick.body.map(|on| (on, self.threads_on(on, &faces)));
        let threads = threads
            .into_iter()
            .flat_map(|(on, threads)| threads.into_iter().map(move |thread| (on, thread)));
        for (on, (uid, at)) in threads {
            let Some(entry) = self.feature(uid) else {
                continue;
            };
            let FeatureDef::Thread(def) = &entry.def else {
                continue;
            };
            let face = &def.faces[at].face;
            if self.status(entry.uid) != Some(&FeatureStatus::Ok) {
                continue;
            }
            // At the size it has in its body if that was scaled after it
            // (mitcad#7249); none where that left the face not round.
            let Some(since) = self.stretch_since(entry.uid, on, &[], face) else {
                continue;
            };
            let custom = def.custom.as_ref();
            let value = |id| self.param_value(id);
            let own_profile = def.diameters.is_some();
            let Some((data, starts)) =
                thread_data(&def.thread, custom, own_profile, def.starts, &value)
            else {
                continue;
            };
            let factor = since.size_factor();
            let data = if factor == 1.0 {
                data
            } else {
                match scaled_thread_size(def.thread.standard, custom, &data, factor) {
                    Ok(data) => data,
                    Err(_) => continue,
                }
            };
            let words = thread_words(&def.thread, &data, starts);
            return Ok(HoleWords::single(vec![
                match def.length.and_then(|id| self.param_value(id)) {
                    Some(length) => {
                        format!("{words} ↧ {}", units.length(length * since.along))
                    }
                    None => words,
                },
            ]));
        }
        // A face of a shaft spline (mitcad#2646): its designation, an
        // internal spline's when its tips are a hole's (concave) faces.
        for face in &faces {
            let Some(entry) = self.feature(face.feature) else {
                continue;
            };
            let FeatureDef::ShaftSpline(def) = &entry.def else {
                continue;
            };
            if self.status(entry.uid) != Some(&FeatureStatus::Ok) {
                return Err(format!("{} is not built", entry.name));
            }
            let mate = def
                .mate
                .and_then(|uid| self.feature(uid))
                .and_then(|m| match &m.def {
                    FeatureDef::ShaftSpline(mate) => Some(mate),
                    _ => None,
                });
            // Tooth 1's tip: on the major circle outside, the minor one
            // inside a bore.
            let internal = pick
                .body
                .and_then(|body| self.body_shape(body))
                .and_then(|shape| {
                    let tip: FaceName = format!("{}:tip(1)", entry.uid).parse().ok()?;
                    self.kernel().face_cylinder(shape, &tip).ok()
                })
                .map_or(def.mate.is_some(), |c| c.internal);
            if let Some(words) = mitcad_model::features::shaft_spline::callout(
                def,
                mate,
                &|id| self.param_value(id),
                internal,
            ) {
                return Ok(HoleWords::single(vec![words]));
            }
        }
        // A face of a shaft groove (mitcad#6397): its designation, then its
        // width and its bottom's diameter or its depth.
        for face in &faces {
            let Some(entry) = self.feature(face.feature) else {
                continue;
            };
            let FeatureDef::ShaftGroove(def) = &entry.def else {
                continue;
            };
            if self.status(entry.uid) != Some(&FeatureStatus::Ok) {
                return Err(format!("{} is not built", entry.name));
            }
            let mate = def
                .mate
                .and_then(|uid| self.feature(uid))
                .and_then(|m| match &m.def {
                    FeatureDef::ShaftGroove(mate) => Some(mate),
                    _ => None,
                });
            let lines = self.shaft_groove_face(entry.uid).and_then(|cut| {
                mitcad_model::features::shaft_groove::callout(
                    def,
                    mate,
                    &|id| self.param_value(id),
                    cut,
                    &|value| units.length(value),
                )
            });
            if let Some(lines) = lines {
                return Ok(HoleWords::single(lines));
            }
        }
        // Any other round face or edge: its diameter.
        let radius = picks
            .single
            .as_ref()
            .and_then(|m| m.circle)
            .map(|c| c.radius)
            .filter(|r| *r > 0.0)
            .or_else(|| {
                let shape = self.body_shape(pick.body?)?;
                let face = pick.face.as_ref()?;
                self.kernel()
                    .face_cylinder(shape, face)
                    .ok()
                    .map(|c| c.radius)
            });
        match radius {
            Some(r) => Ok(HoleWords::single(vec![format!(
                "Ø{}",
                units.length(2.0 * r)
            )])),
            None => Err("a hole callout points at a hole: its round face or edge".to_owned()),
        }
    }

    fn hole_callout_sizes(&self, pick: &MeasurePick) -> Option<CalloutSizes> {
        picked_faces(pick).iter().find_map(|face| {
            let HoleFace { hole, .. } = HoleFace::of(face)?;
            let entry = self.feature(hole.feature)?;
            let FeatureDef::Hole(def) = &entry.def else {
                return None;
            };
            let sizes = self.hole_input(def, &hole, pick).ok()?;
            let (count, _) = self.holes_alike(def, &hole, &sizes, pick).ok()?;
            let tolerance = self.diameter_tolerance(def, &hole, sizes.hole.diameter);
            Some(CalloutSizes {
                count,
                sizes,
                wall: hole.wall(),
                counterbore: hole.part("cbore_wall"),
                countersink: hole.part("csink"),
                tolerance,
            })
        })
    }

    fn hole_size_words(&self, face: &FaceName, diameter: f64, units: Units) -> Option<String> {
        let HoleFace { hole, wall: true } = HoleFace::of(face)? else {
            return None;
        };
        let FeatureDef::Hole(def) = &self.feature(hole.feature)?.def else {
            return None;
        };
        self.diameter_tolerance(def, &hole, diameter)
            .map(|tolerance| toleranced_diameter(diameter, &tolerance, units))
    }

    fn hole_callout_anchor(
        &self,
        pick: &MeasurePick,
        at: Option<Vec3>,
        toward: Option<Vec3>,
    ) -> Option<Vec3> {
        let pick = &self.pick_named_now(pick);
        let face = pick.face.as_ref()?;
        let shape = self.body_shape(pick.body?)?;
        let cylinder = self.kernel().face_cylinder(shape, face).ok()?;
        let transform = self.pick_transform(pick).ok()?;
        let axis = unit(transform.apply_vector(cylinder.axis.direction))?;
        let low = transform.apply_point(cylinder.axis.origin);
        let high = add_scaled(low, axis, cylinder.length);
        // The end the annotation is seen from: the hole's opening there.
        let up = toward.unwrap_or([0.0, 0.0, 1.0]);
        let rim = if dot(sub(high, low), up) >= 0.0 {
            high
        } else {
            low
        };
        let radial = at
            .and_then(|p| {
                let off = sub(p, rim);
                unit(add_scaled(off, axis, -dot(off, axis)))
            })
            .unwrap_or_else(|| across(axis));
        Some(add_scaled(rim, radial, cylinder.radius))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hole_is_told_from_its_copies() {
        let of = |name: &str| HoleFace::of(&name.parse().unwrap()).unwrap();
        let hole = of("F3:hole0.wall#1");
        assert!(hole.wall && hole.hole.copies.is_empty(), "{hole:?}");
        let copy = of("F4:inst2(F3:hole0.wall)");
        assert!(copy.wall, "{copy:?}");
        assert_eq!(copy.hole.copies, [(FeatureUid(4), "inst2".to_owned())]);
        assert_ne!(copy.hole, hole.hole);
        // Its other faces, and a thread cut into it, are that copy's.
        for name in [
            "F4:inst2(F3:hole0.wall)#1",
            "F4:inst2(F3:hole0.cbore_wall)",
            "F4:inst2(F3:thread(F3:hole0.wall))",
            "F5:thread(F4:inst2(F3:hole0.wall))",
        ] {
            assert_eq!(of(name).hole, copy.hole, "{name}");
        }
        assert!(!of("F4:inst2(F3:hole0.cbore_wall)").wall);
        assert!(!of("F5:thread(F4:inst2(F3:hole0.wall))").wall);
        // A copy of a copy.
        let twice = of("F6:inst1(F4:inst2(F3:hole0.wall))");
        assert_eq!(twice.hole.copies.len(), 2, "{twice:?}");
    }

    #[test]
    fn a_bodys_holes_are_counted_once_each_with_their_axes() {
        let round = |name: &str, x: f64, radius: f64| mitcad_model_drawing::annotate::RoundFace {
            face: name.parse().unwrap(),
            names: vec![name.parse().unwrap()],
            origin: [x, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius,
        };
        let geometry = BodyGeometry {
            cylinders: vec![
                round("F3:hole0.cbore_wall", 1.0, 5.0),
                round("F3:hole0.wall#0", 2.0, 3.0),
                round("F3:hole0.wall#1", 2.0, 3.0),
                round("F4:inst1(F3:hole0.wall)", 7.0, 3.0),
                round("F9:hole0.wall", 9.0, 3.0),
                round("F2:side(c1)", 0.0, 40.0),
            ],
            ..BodyGeometry::default()
        };
        let holes = holes_on(&geometry, FeatureUid(3));
        assert_eq!(holes.len(), 2);
        // The wall's axis, not the counterbore's listed before it.
        assert_eq!(holes[0].axis.unwrap().0, [2.0, 0.0, 0.0]);
        assert_eq!(holes[0].wall.as_ref().unwrap().1, 3.0);
        assert_eq!(holes[1].axis.unwrap().0, [7.0, 0.0, 0.0]);
    }

    /// A piece of a modeled thread on hole F3's wall, its axis along Z
    /// through `at`.
    fn thread_piece(name: &str, at: [f64; 2]) -> mitcad_model_drawing::annotate::RoundFace {
        mitcad_model_drawing::annotate::RoundFace {
            face: name.parse().unwrap(),
            names: vec![name.parse().unwrap()],
            origin: [at[0], at[1], 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 3.4,
        }
    }

    #[test]
    fn a_modeled_threads_crests_give_the_axis_where_no_wall_is_left() {
        // mitcad#7032: the crest off the wall, on the hole, a pattern's
        // copy, a mirror's copy of the hole and one of the copy.
        let geometry = BodyGeometry {
            cylinders: vec![
                thread_piece("F3:low_thread(F3:hole0.wall)#0", [60.0, 0.0]),
                thread_piece("F3:thread(F3:hole0.wall)#7", [60.0, 0.0]),
                thread_piece("F4:inst1(F3:thread(F3:hole0.wall)#7)", [0.0, 60.0]),
                thread_piece("F6:inst1(F3:high_thread(F3:hole0.wall)#0)", [-60.0, 0.0]),
                thread_piece(
                    "F6:inst1(F4:inst1(F3:high_thread(F3:hole0.wall)#0))",
                    [0.0, -60.0],
                ),
            ],
            ..BodyGeometry::default()
        };
        let holes = holes_on(&geometry, FeatureUid(3));
        assert_eq!(holes.len(), 4);
        assert!(holes.iter().all(|h| h.wall.is_none() && h.axis.is_some()));
        let circle = circle_of(&holes.iter().collect::<Vec<_>>()).unwrap();
        assert!((circle.diameter - 120.0).abs() < 1e-9, "{circle:?}");
        assert!(circle.spacing.is_some_and(|even| even.full), "{circle:?}");
    }

    #[test]
    fn a_hole_without_a_round_face_is_counted_and_has_no_circle() {
        let rounded: FaceName = "F4:inst3(F5:thread(F3:hole0.wall)#7)".parse().unwrap();
        let geometry = BodyGeometry {
            cylinders: vec![
                thread_piece("F3:thread(F3:hole0.wall)#7", [60.0, 0.0]),
                thread_piece("F4:inst1(F3:thread(F3:hole0.wall)#7)", [0.0, 60.0]),
                thread_piece("F4:inst2(F3:thread(F3:hole0.wall)#7)", [-60.0, 0.0]),
            ],
            curved: vec![mitcad_model_drawing::annotate::CurvedFace {
                face: rounded.clone(),
                names: vec![rounded],
                surface: SurfaceGeometry::Other {
                    kind: "bspline".to_owned(),
                },
            }],
            ..BodyGeometry::default()
        };
        let holes = holes_on(&geometry, FeatureUid(3));
        assert_eq!(holes.len(), 4);
        assert!(holes[3].axis.is_none());
        assert!(circle_of(&holes.iter().collect::<Vec<_>>()).is_none());
        assert!(circle_of(&holes[..3].iter().collect::<Vec<_>>()).is_some());
    }
}
