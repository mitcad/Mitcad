// SPDX-License-Identifier: MIT
//! The kernel's part of a Wing Structure (mitcad#7196): the solids of the
//! ribs and of the spars' members, made where they are.
//!
//! A flat rib is its outline with its openings, extruded: no Boolean. Only
//! an opening that is open to the rib's edge or runs into another one, and
//! every opening of a conforming rib, is cut. A member is its section
//! extruded along its axis, or swept along a path of its own.
//!
//! Faces are named by what they are, with the number of the body they were
//! made for as the key, so that they are told apart in a joined structure
//! too: `inner(1001003)`, `outer(…)` a rib's two faces, `upper(…)`,
//! `lower(…)`, `trailing_edge(…)` and the others its edge's, `opening1_…(…)`
//! its opening's for the spar 1 (`opening1_round(…)`, or `opening1_front(…)`
//! and the others of a member with corners; the same in both modes of a
//! rib); a member's `start(…)`, `end(…)`, `side(…)`, `upper(…)`, …, a run
//! after the first with the run's number behind the role (`side2(…)`).
//! `hole1_2_…(…)` is the second lightening opening of the definition 1,
//! `seat1_…(…)` a rib's notch round the rod 1. The other parts are
//! [`parts`]'.

/// Edge stock, skins, joints and control surfaces.
mod parts;
pub use parts::Tools;

use std::collections::{BTreeMap, BTreeSet};

use mitcad_model_base::segments::NamedSegment;
use mitcad_vec3::{add_scaled, cross, dot, norm, scale, sub, unit};
use mitcad_wing::Wing;
use mitcad_wing::envelope::{RibSolid, RibSurface, conforming};
use mitcad_wing::keys::BodyOf;
use mitcad_wing::lightening::Hole;
use mitcad_wing::openings::Opening;
use mitcad_wing::spars::{Member, Run, RunSection};
use mitcad_wing::spec::RibMode;

use super::fit::Rib;
use super::source::Site;
use crate::exchange::BodyKind;
use crate::features::face_refs::kernel_error;
use crate::ids::{EntityUid, FeatureUid};
use crate::kernel::{BooleanOp, ExtrudeSpec, Kernel, PatchBodySpec, SurfacePatch};
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
use crate::sweeps::{LoftEnd, LoftSection, LoftSpec, PathCurve, SweepOrientation, SweepSpec};
use crate::topo::{FaceName, RegionKey, RoleKey, SegmentKey};
use crate::transform::{PrimitiveShape, PrimitiveSpec};

/// How far a tool reaches past what it cuts, mm, so that it overlaps rather
/// than touches.
const REACH: f64 = 1.0;

/// Planes whose unit normals' cross product is no longer than this are
/// parallel.
const PARALLEL: f64 = 1e-9;

/// The least distance the faces of a conforming rib are sewn within, mm.
const SEWING_TOLERANCE: f64 = 1e-4;

/// The solids of one feature.
pub struct Maker<'a, K: Kernel> {
    pub kernel: &'a K,
    pub feature: FeatureUid,
    pub site: Site,
}

/// A solid of a joined structure.
pub struct Joined<S> {
    /// Its number: [`BodyOf::Joined`]'s for the one with the lowest of the numbers its
    /// parts would have as bodies, the others the lowest of theirs.
    pub body: u32,
    /// The numbers its parts would have.
    pub parts: BTreeSet<u32>,
    pub shape: S,
}

/// A closed loop's curves with the names of the faces they sweep.
type Loop = Vec<(FaceName, SegmentGeometry)>;

/// A region and what its segments' faces are called.
struct Outlined {
    region: ProfileRegion,
    names: Vec<(SegmentKey, FaceName)>,
}

/// The region within the first loop and outside the others.
fn outlined(loops: Vec<Loop>) -> Result<Outlined, String> {
    const EMPTY: &str = "a part of the wing structure has no outline";
    let mut names = Vec::new();
    let mut profile = Vec::with_capacity(loops.len());
    // The curves' numbers only join each outline up; the faces are renamed.
    let mut first = 1_u32;
    for one in loops {
        let count = u32::try_from(one.len()).map_err(|e| e.to_string())?;
        if count == 0 {
            return Err(EMPTY.to_owned());
        }
        let mut segments = Vec::with_capacity(one.len());
        for (i, (name, geometry)) in (0..count).zip(one) {
            let id = |k: u32| EntityUid(first + k % count);
            let key = if count == 1 {
                SegmentKey::closed(id(0))
            } else {
                SegmentKey::between(id(i), id(i + count - 1), id(i + 1))
            };
            names.push((key.clone(), name));
            segments.push(ProfileSegment { key, geometry });
        }
        first += count;
        profile.push(ProfileLoop { segments });
    }
    let key = profile
        .first()
        .and_then(|outer| RegionKey::new(outer.segments.iter().map(|s| s.key.clone())))
        .ok_or(EMPTY)?;
    Ok(Outlined {
        region: ProfileRegion {
            key,
            loops: profile,
        },
        names,
    })
}

/// A rectangle about `center`, `half` to every side.
fn square(name: &FaceName, center: [f64; 2], half: f64) -> Loop {
    let corner = |x: f64, y: f64| [center[0] + x * half, center[1] + y * half];
    let corners = [
        corner(-1.0, -1.0),
        corner(1.0, -1.0),
        corner(1.0, 1.0),
        corner(-1.0, 1.0),
    ];
    (0..4)
        .map(|i| {
            let line = SegmentGeometry::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            };
            (name.clone(), line)
        })
        .collect()
}

/// A model curve in the mirror plane of `mirror`'s other side.
fn mirrored_curve(
    mirror: &crate::transform::Transform,
    curve: &crate::kernel::Curve3,
) -> crate::kernel::Curve3 {
    use crate::kernel::Curve3;
    let turned = |v: [f64; 3]| v.map(|c| -c);
    // The turn about an axis goes the other way round in a mirror: about
    // the mirrored axis' opposite it is the same again.
    match crate::sketch::project::transform_curve(mirror, curve) {
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => Curve3::Conic {
            center,
            normal: turned(normal),
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        },
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => Curve3::Helix {
            center,
            axis: turned(axis),
            x_axis,
            radius,
            pitch: -pitch,
            start,
            end,
        },
        curve => curve,
    }
}

/// A path on the other side of the root's plane.
pub fn mirrored_path(root: &SketchFrame, path: &[PathCurve]) -> Result<Vec<PathCurve>, String> {
    let mirror = crate::transform::Transform::mirror(root.origin, root.normal())
        .ok_or("the wing's root has no plane")?;
    Ok(path
        .iter()
        .map(|piece| PathCurve {
            name: piece.name.clone(),
            curve: mirrored_curve(&mirror, &piece.curve),
        })
        .collect())
}

impl<K: Kernel> Maker<'_, K> {
    fn name(&self, role: &str, body: u32) -> FaceName {
        FaceName::new(self.feature, role, Some(RoleKey::Index(body)))
    }

    /// The segments' faces named `<prefix><their name><suffix>`; one that
    /// comes twice gets a number behind it.
    fn named(&self, segments: &[NamedSegment], [prefix, suffix]: [&str; 2], body: u32) -> Loop {
        let mut seen: BTreeMap<&str, u32> = BTreeMap::new();
        segments
            .iter()
            .map(|segment| {
                let count = seen.entry(segment.name.as_str()).or_default();
                *count += 1;
                let role = match *count {
                    1 => format!("{prefix}{}{suffix}", segment.name),
                    n => format!("{prefix}{}{suffix}_{n}", segment.name),
                };
                (self.name(&role, body), segment.geometry.clone())
            })
            .collect()
    }

    fn renamed(
        &self,
        shape: &K::Shape,
        outlined: &Outlined,
        caps: Option<[FaceName; 2]>,
    ) -> Result<K::Shape, String> {
        let mut names: Vec<(FaceName, FaceName)> = outlined
            .names
            .iter()
            .map(|(key, name)| (FaceName::side(self.feature, key.clone()), name.clone()))
            .collect();
        if let Some([start, end]) = caps {
            let key = &outlined.region.key;
            names.push((FaceName::start(self.feature, key.clone()), start));
            names.push((FaceName::end(self.feature, key.clone()), end));
        }
        self.kernel
            .rename_faces(shape, "", &names)
            .map_err(kernel_error)
    }

    /// The loops extruded along `direction` from `from` to `to`.
    fn prism(
        &self,
        frame: SketchFrame,
        loops: Vec<Loop>,
        direction: [f64; 3],
        [from, to]: [f64; 2],
        caps: [FaceName; 2],
    ) -> Result<K::Shape, String> {
        let outlined = outlined(loops)?;
        let shape = self
            .kernel
            .extrude(&ExtrudeSpec {
                feature: self.feature,
                frame,
                regions: std::slice::from_ref(&outlined.region),
                direction,
                start: from,
                end: to,
            })
            .map_err(kernel_error)?;
        self.renamed(&shape, &outlined, Some(caps))
    }

    /// `body` without `tool`; parts it falls into stay one shape.
    fn cut(&self, body: K::Shape, tool: &K::Shape) -> Result<K::Shape, String> {
        let cut = self
            .kernel
            .boolean(BooleanOp::Cut, &[&body], tool)
            .map_err(kernel_error)?;
        if !cut.touched.first().copied().unwrap_or(false) {
            return Ok(body);
        }
        let mut pieces: Vec<K::Shape> = cut.pieces.into_iter().map(|p| p.shape).collect();
        match pieces.len() {
            0 => Err(
                "an opening leaves nothing of a rib: change the spar's size, its place or \
                      its cutout"
                    .to_owned(),
            ),
            1 => Ok(pieces.remove(0)),
            _ => self.united(&pieces),
        }
    }

    fn united(&self, shapes: &[K::Shape]) -> Result<K::Shape, String> {
        let shapes: Vec<&K::Shape> = shapes.iter().collect();
        self.kernel.unite(&shapes).map_err(kernel_error)
    }

    /// The solid of a rib with its openings.
    pub fn rib(&self, wing: &Wing, rib: &Rib) -> Result<K::Shape, String> {
        let body = rib.place.body;
        let half = rib.seat.thickness / 2.0;
        let outwards = self.site.vector(rib.seat.normal);
        let frame = self.site.frame(&rib.outline.plane);
        let caps = || [self.name("inner", body), self.name("outer", body)];
        let flat = rib.shape.mode == RibMode::Flat;
        let opening = |opening: &Opening| {
            let prefix = format!("opening{}_", opening.spar);
            self.named(&opening.outline, [&prefix, ""], body)
        };
        let hole = |hole: &Hole| {
            let prefix = format!("hole{}_{}_", hole.of, hole.n);
            self.named(&hole.outline, [&prefix, ""], body)
        };
        let mut shape = if flat {
            let mut loops = vec![self.named(&rib.outline.segments, ["", ""], body)];
            loops.extend(rib.openings.iter().filter(|o| o.inside).map(opening));
            loops.extend(rib.holes.iter().map(hole));
            self.prism(frame, loops, outwards, [-half, half], caps())?
        } else {
            self.conforming(&conforming(wing, &rib.seat, &rib.shape)?, body)?
        };
        let reach = half + REACH;
        let through = |one: Loop| self.prism(frame, vec![one], outwards, [-reach, reach], caps());
        if !flat {
            for one in &rib.holes {
                shape = self.cut(shape, &through(hole(one))?)?;
            }
        }
        // Rods in the rib's own edge, and what is open to it.
        let rods = rib.seats.rods.iter().map(|one| (one, "seat"));
        let cuts = rib
            .openings
            .iter()
            .filter(|o| !(flat && o.inside))
            .map(|one| (one, "opening"))
            .chain(rods);
        for (one, role) in cuts {
            let prefix = format!("{role}{}_", one.spar);
            if one.volume.is_empty() {
                let tool = through(self.named(&one.outline, [&prefix, ""], body))?;
                shape = self.cut(shape, &tool)?;
            } else {
                for (i, run) in one.volume.iter().enumerate() {
                    let tool = self.run(run, &prefix, &run_suffix(i), body)?;
                    shape = self.cut(shape, &tool)?;
                }
            }
        }
        Ok(shape)
    }

    /// The solid of a conforming rib: its surfaces and its two plane faces
    /// sewn together.
    fn conforming(&self, rib: &RibSolid, body: u32) -> Result<K::Shape, String> {
        let tolerance = (2.0 * rib.deviation).max(SEWING_TOLERANCE);
        let patches: Vec<SurfacePatch> = rib
            .surfaces
            .iter()
            .map(|surface| self.patch(surface, body))
            .collect();
        let mut sheets = vec![
            self.kernel
                .patch_body(&PatchBodySpec {
                    patches: &patches,
                    closed: false,
                    tolerance,
                    flat_as_planes: false,
                })
                .map_err(kernel_error)?,
        ];
        // Of a solid that is longer than the rib the ends are cut away.
        let roles = match rib.between {
            None => ["inner", "outer"],
            Some(_) => ["inner_end", "outer_end"],
        };
        for (face, role) in rib.faces.iter().zip(roles) {
            let outline = outlined(vec![self.named(&face.outline, ["", ""], body)])?;
            let sheet = self
                .kernel
                .patch_regions(
                    self.feature,
                    &self.site.frame(&face.plane),
                    std::slice::from_ref(&outline.region),
                )
                .map_err(kernel_error)?;
            let patch = FaceName::new(
                self.feature,
                "patch",
                Some(RoleKey::Region(outline.region.key.clone())),
            );
            for one in sheet {
                sheets.push(
                    self.kernel
                        .rename_faces(&one, "", &[(patch.clone(), self.name(role, body))])
                        .map_err(kernel_error)?,
                );
            }
        }
        let sheets: Vec<&K::Shape> = sheets.iter().collect();
        let solid = self
            .kernel
            .stitch(&sheets, tolerance)
            .map_err(kernel_error)?;
        if !matches!(self.kernel.body_kind(&solid), Ok(BodyKind::Solid)) {
            return Err(
                "the surfaces of a conforming rib do not close into a solid: make the rib flat \
                 or change its thickness"
                    .to_owned(),
            );
        }
        let Some([inner, outer]) = &rib.between else {
            return Ok(solid);
        };
        // What lies between the two planes, in a block that holds it all.
        let frame = self.site.frame(inner);
        let far = sub(outer.origin, inner.origin);
        let normal = inner.normal();
        let along = dot(far, normal);
        let half = rib
            .surfaces
            .iter()
            .flat_map(|surface| &surface.poles)
            .map(|pole| norm(sub(*pole, inner.origin)))
            .fold(0.0, f64::max)
            + REACH;
        let direction = self.site.vector(scale(normal, along.signum()));
        let edge = self.name("beside", body);
        let slab = self.prism(
            frame,
            vec![square(&edge, [0.0, 0.0], half)],
            direction,
            [0.0, along.abs()],
            [self.name("inner", body), self.name("outer", body)],
        )?;
        let mut within: Vec<K::Shape> = self
            .kernel
            .boolean(BooleanOp::Intersect, &[&solid], &slab)
            .map_err(kernel_error)?
            .pieces
            .into_iter()
            .map(|piece| piece.shape)
            .collect();
        match within.len() {
            0 => Err("nothing is left of a conforming rib between its two faces".to_owned()),
            1 => Ok(within.remove(0)),
            _ => self.united(&within),
        }
    }

    fn patch(&self, surface: &RibSurface, body: u32) -> SurfacePatch {
        SurfacePatch {
            face: self.name(&surface.name, body),
            u_degree: surface.u_degree,
            v_degree: surface.v_degree,
            nu: surface.nu,
            nv: surface.nv,
            poles: surface.poles.iter().map(|p| self.site.point(*p)).collect(),
            u_knots: surface.u_knots.clone(),
            u_mults: surface.u_mults.clone(),
            v_knots: surface.v_knots.clone(),
            v_mults: surface.v_mults.clone(),
        }
    }

    /// The solid of a member; `path`: the curve of one with a path of its
    /// own, on this side of the root.
    pub fn member(
        &self,
        member: &Member,
        body: u32,
        path: Option<&[PathCurve]>,
    ) -> Result<K::Shape, String> {
        if member.swept {
            let path = path.ok_or("a spar's own path is not there")?;
            return self.swept(member, body, path);
        }
        let mut runs = member
            .runs
            .iter()
            .enumerate()
            .map(|(i, run)| self.run(run, "", &run_suffix(i), body))
            .collect::<Result<Vec<_>, _>>()?;
        match runs.len() {
            0 => Err("a spar has no length: its two ends are at one place".to_owned()),
            1 => Ok(runs.remove(0)),
            _ => self.united(&runs),
        }
    }

    fn swept(&self, member: &Member, body: u32, path: &[PathCurve]) -> Result<K::Shape, String> {
        let loops = member
            .profile
            .iter()
            .map(|one| self.named(one, ["", ""], body))
            .collect();
        let outlined = outlined(loops)?;
        let shape = self
            .kernel
            .sweep(&SweepSpec {
                feature: self.feature,
                frame: self.site.frame(&member.frame),
                regions: std::slice::from_ref(&outlined.region),
                path,
                extent1: 1.0,
                extent2: 1.0,
                orientation: SweepOrientation::Perpendicular,
                twist: 0.0,
                taper: 0.0,
                guide: None,
                binormal: None,
                end_scale: 1.0,
                path_frame: None,
                tips: [None, None],
                older_start: false,
            })
            .map_err(kernel_error)?;
        self.renamed(
            &shape,
            &outlined,
            Some([self.name("start", body), self.name("end", body)]),
        )
    }

    /// The solid of a run between its two planes; with a `prefix` that of
    /// an opening, whose faces have the same names in a flat rib and in a
    /// conforming one.
    fn run(&self, run: &Run, prefix: &str, suffix: &str, body: u32) -> Result<K::Shape, String> {
        let round = !prefix.is_empty() && matches!(run.section, RunSection::Round { .. });
        let loops = |end: usize| -> Vec<Loop> {
            let mut loops = run.loops(end);
            // A round member's one face is its side, its opening's the round
            // one: the straight pieces of an oblique hole are its sides.
            if round {
                for segment in loops.iter_mut().flatten() {
                    "round".clone_into(&mut segment.name);
                }
            }
            loops
                .iter()
                .map(|one| self.named(one, [prefix, suffix], body))
                .collect()
        };
        let caps = || {
            [
                self.name(&format!("{prefix}start{suffix}"), body),
                self.name(&format!("{prefix}end{suffix}"), body),
            ]
        };
        let axis = sub(run.to, run.from);
        let length = norm(axis);
        let direction = unit(axis).ok_or("a spar has no length: its two ends are at one place")?;
        if let (RunSection::Round { radius, .. }, Some(seam)) = (&run.section, run.seam) {
            let side = self.name(&format!("{prefix}round{suffix}"), body);
            let beyond = self.name(&format!("{prefix}beyond{suffix}"), body);
            return self.seamed(run, *radius, [direction, seam], [side, beyond], caps());
        }
        let normals = run.ends.map(|plane| plane.normal());
        let parallel = norm(cross(normals[0], normals[1])) <= PARALLEL;
        let frame = self.site.frame(&run.ends[0]);
        let same = match run.section {
            RunSection::Round { .. } => true,
            RunSection::Corners { parallel, .. } => parallel,
        };
        if !same {
            return self.lofted(run, [loops(0), loops(1)], caps());
        }
        let along = self.site.vector(direction);
        if parallel {
            return self.prism(frame, loops(0), along, [0.0, length], caps());
        }
        // Made past the leaning end and cut off there. How long its lines
        // are between the two planes, and how wide it is in the end's:
        let slopes = normals.map(|normal| dot(direction, normal));
        let ([near, far], width) = match run.section {
            RunSection::Round { radius, .. } => {
                let lean = radius
                    * norm(sub(
                        scale(normals[1], 1.0 / slopes[1]),
                        scale(normals[0], 1.0 / slopes[0]),
                    ));
                ([length - lean, length + lean], radius / slopes[1].abs())
            }
            RunSection::Corners { outer, .. } => {
                let lengths: [f64; 4] =
                    std::array::from_fn(|i| dot(sub(outer[1][i], outer[0][i]), direction));
                (
                    [
                        lengths.iter().copied().fold(f64::INFINITY, f64::min),
                        lengths.iter().copied().fold(length, f64::max),
                    ],
                    outer[1]
                        .iter()
                        .map(|corner| norm(sub(*corner, run.to)))
                        .fold(0.0, f64::max),
                )
            }
        };
        if !(far + width).is_finite() || near <= 0.0 {
            return Err(
                "a spar is too short for the angle between the planes it ends in".to_owned(),
            );
        }
        // From here on along the axis, past every end of its lines.
        let far = far + REACH;
        let past = far - near + REACH;
        let [first, last] = caps();
        let beyond = self.name(&format!("{prefix}beyond{suffix}"), body);
        let long = self.prism(frame, loops(0), along, [0.0, far], [first, beyond.clone()])?;
        // As wide as the section is there and what leans on past it.
        self.cut_off(long, run, 1, [width + past, past], [last, beyond])
    }

    /// `body` without what is past an end (0 or 1) of a run it was made for:
    /// `half` to every side of the axis and `depth` along the plane's normal.
    fn cut_off(
        &self,
        body: K::Shape,
        run: &Run,
        end: usize,
        [half, depth]: [f64; 2],
        [cap, beyond]: [FaceName; 2],
    ) -> Result<K::Shape, String> {
        let plane = &run.ends[end];
        let at = sub([run.from, run.to][end], plane.origin);
        let center = [dot(at, plane.x_axis), dot(at, plane.y_axis)];
        let normal = plane.normal();
        // Along the run at its outer end, against it at its inner one.
        let along = dot(sub(run.to, run.from), normal).signum();
        let away = if end == 0 { -along } else { along };
        let block = self.prism(
            self.site.frame(plane),
            vec![square(&beyond, center, half)],
            self.site.vector(scale(normal, away)),
            [0.0, depth],
            [cap, beyond],
        )?;
        self.cut(body, &block)
    }

    /// The solid of a round run whose face has its seam at a given side: a
    /// cylinder about the axis, cut off in the two planes.
    fn seamed(
        &self,
        run: &Run,
        radius: f64,
        [direction, seam]: [[f64; 3]; 2],
        [side, beyond]: [FaceName; 2],
        caps: [FaceName; 2],
    ) -> Result<K::Shape, String> {
        // How far from the axis' point in an end's plane its rim is along
        // the axis.
        let leans = run.ends.map(|plane| {
            radius * norm(cross(direction, plane.normal())) / dot(direction, plane.normal()).abs()
        });
        let [before, after] = leans.map(|lean| lean + REACH);
        // (Of a mirrored half the frame is made anew: it stays right-handed.)
        let [axis, x_axis] = [direction, seam].map(|v| self.site.vector(v));
        let long = self
            .kernel
            .primitive(&PrimitiveSpec {
                feature: self.feature,
                frame: SketchFrame {
                    origin: self.site.point(add_scaled(run.from, direction, -before)),
                    x_axis,
                    y_axis: cross(axis, x_axis),
                },
                shape: PrimitiveShape::Cylinder {
                    radius,
                    height: before + norm(sub(run.to, run.from)) + after,
                },
            })
            .map_err(kernel_error)?;
        let names = [
            ("side0", side),
            ("bottom", beyond.clone()),
            ("top", beyond.clone()),
        ]
        .map(|(role, name)| (FaceName::new(self.feature, role, None), name));
        let mut shape = self
            .kernel
            .rename_faces(&long, "", &names)
            .map_err(kernel_error)?;
        for (end, (lean, cap)) in leans.into_iter().zip(caps).enumerate() {
            // Past all of the cylinder that is beyond the plane.
            let size = lean + radius + 2.0 * REACH;
            shape = self.cut_off(shape, run, end, [size, size], [cap, beyond.clone()])?;
        }
        Ok(shape)
    }

    /// A run whose section changes: straight lines between its two ends.
    fn lofted(
        &self,
        run: &Run,
        loops: [Vec<Loop>; 2],
        caps: [FaceName; 2],
    ) -> Result<K::Shape, String> {
        self.ruled(run.ends.map(|plane| self.site.frame(&plane)), loops, caps)
    }

    /// Straight lines from the loops on one plane to those on another.
    fn ruled(
        &self,
        frames: [SketchFrame; 2],
        [from, to]: [Vec<Loop>; 2],
        caps: [FaceName; 2],
    ) -> Result<K::Shape, String> {
        let ends = [outlined(from)?, outlined(to)?];
        let shape = self
            .kernel
            .loft(&LoftSpec {
                feature: self.feature,
                sections: frames
                    .into_iter()
                    .zip(&ends)
                    .map(|(frame, end)| LoftSection::Region {
                        frame,
                        region: &end.region,
                    })
                    .collect(),
                ruled: true,
                closed: false,
                solid: true,
                centerline: None,
                rails: Vec::new(),
                start: LoftEnd::default(),
                end: LoftEnd::default(),
                centerline_frame: None,
                centerline_parallel: false,
                merge_tangent_edges: false,
                start_face: None,
                end_face: None,
                reverse_pairing: false,
                keep_opening: false,
                matches: Vec::new(),
                perpendicular_at: Vec::new(),
            })
            .map_err(kernel_error)?;
        self.renamed(&shape, &ends[0], Some(caps))
    }

    /// The solids of all parts: what touches is one, the rest stay apart.
    /// The order of the parts and of the kernel's solids does not matter.
    /// `first_one`: the solid with the lowest number is the structure's one body.
    pub fn joined(
        &self,
        shapes: &[K::Shape],
        first_one: bool,
    ) -> Result<Vec<Joined<K::Shape>>, String> {
        const LOST: &str = "the joined wing structure does not tell its parts apart";
        let whole = match shapes {
            [one] => one.clone(),
            shapes => self.united(shapes)?,
        };
        let mut found: BTreeMap<u32, (BTreeSet<u32>, Vec<K::Shape>)> = BTreeMap::new();
        for solid in self.kernel.solids(&whole).map_err(kernel_error)? {
            let parts: BTreeSet<u32> = self
                .kernel
                .faces(&solid)
                .map_err(kernel_error)?
                .iter()
                .flat_map(|face| &face.names)
                .filter_map(|name| name.parse::<FaceName>().ok())
                .filter_map(|name| match name.key {
                    Some(RoleKey::Index(body)) if name.feature == self.feature => Some(body),
                    _ => None,
                })
                .collect();
            let first = *parts.first().ok_or(LOST)?;
            let (all, solids) = found.entry(first).or_default();
            all.extend(parts);
            solids.push(solid);
        }
        found
            .into_iter()
            .enumerate()
            .map(|(i, (first, (parts, mut solids)))| {
                // The two pieces of a rib that a cutout parts are one body.
                let shape = if solids.len() == 1 {
                    solids.remove(0)
                } else {
                    self.united(&solids)?
                };
                Ok(Joined {
                    body: if i == 0 && first_one {
                        BodyOf::Joined.number()?
                    } else {
                        first
                    },
                    parts,
                    shape,
                })
            })
            .collect()
    }
}

/// What the roles of a member's run have behind them: its number from the
/// second one on.
fn run_suffix(index: usize) -> String {
    if index == 0 {
        String::new()
    } else {
        (index + 1).to_string()
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::*;
    use crate::kernel::Curve3;

    /// A quarter circle from (10, 0, 5) over (0, 10, 5), and a turn of a
    /// helix, mirrored in z = 0: the points are the mirrored points, in the
    /// same order.
    #[test]
    fn a_mirrored_path_runs_the_same_way_on_the_other_side() {
        let arc = Curve3::Conic {
            center: [0.0, 0.0, 5.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 10.0,
            minor: 10.0,
            start: 0.0,
            end: FRAC_PI_2,
            closed: false,
        };
        let helix = Curve3::Helix {
            center: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            radius: 10.0,
            pitch: 4.0,
            start: 0.0,
            end: FRAC_PI_2,
        };
        let path = [arc, helix].map(|curve| PathCurve {
            name: "c1".to_owned(),
            curve,
        });
        let mirrored = mirrored_path(&SketchFrame::XY, &path).unwrap();
        for (piece, heights) in mirrored.iter().zip([[-5.0, -5.0], [0.0, -1.0]]) {
            let points = crate::features::path::samples(&piece.curve);
            let ends = [points[0], points[points.len() - 1]];
            let wanted = [[10.0, 0.0, heights[0]], [0.0, 10.0, heights[1]]];
            for (found, wanted) in ends.iter().zip(wanted) {
                assert!(norm(sub(*found, wanted)) < 1e-9, "{found:?} {wanted:?}");
            }
        }
    }
}
