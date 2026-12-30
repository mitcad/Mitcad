// SPDX-License-Identifier: MIT
//! The solids of edge stock, skins, joints and control surfaces, and what is
//! cut for them from the ribs and the spars (mitcad#7785).
//!
//! A body between two sections of the wing ([`LevelSolid`]) is its faces and
//! its two plane ends sewn together, as a conforming rib is. A bar is kept
//! within the wing by an intersection, and what one part needs of another is
//! cut from it: a control surface's opening, a hinge's recess, a joiner's
//! socket, the room of a skin on a part of the chord.
//!
//! The faces a tool leaves have the number of the part that needs them as
//! their key: `face_opening(…)` of a control surface, `recess1_…(…)` of its
//! first hinge, `socket1_…(…)` of a joint.

use std::f64::consts::PI;

use mitcad_vec3::{norm, sub};
use mitcad_wing::Wing;
use mitcad_wing::controls::{Hinge, Leaf};
use mitcad_wing::edges::EdgeSide;
use mitcad_wing::keys::{BodyOf, PartClass};
use mitcad_wing::layout::Plane;
use mitcad_wing::level::LevelSolid;
use mitcad_wing::skins;
use mitcad_wing::spars::{Member, Run};

use super::super::assembly::{ControlBody, EdgeBody, SkinBody};
use super::super::fit::{Fit, Rib, drawn};
use super::super::settings::Settings;
use super::{Loop, Maker, SEWING_TOLERANCE, outlined, run_suffix};
use crate::exchange::BodyKind;
use crate::features::face_refs::kernel_error;
use crate::kernel::{BooleanOp, Kernel, PatchBodySpec, SurfacePatch};
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;
use mitcad_model_base::segments::NamedSegment;

/// A tool and from where to where it is along z.
struct Tool<S> {
    span: [f64; 2],
    shape: S,
}

/// What the parts of one half need of each other.
pub struct Tools<S> {
    /// Of each control surface.
    openings: Vec<Tool<S>>,
    /// The hinges' leaves in the wing.
    recesses: Vec<Tool<S>>,
    /// The joints' parts with their clearance.
    sockets: Vec<Tool<S>>,
}

fn reaches([low, high]: [f64; 2], [from, to]: [f64; 2]) -> bool {
    low < to && high > from
}

/// From where to where runs are along z, with all of their width.
fn span_of(runs: &[Run]) -> [f64; 2] {
    runs.iter()
        .map(Run::span)
        .fold([f64::INFINITY, f64::NEG_INFINITY], |span, own| {
            [span[0].min(own[0]), span[1].max(own[1])]
        })
}

impl<K: Kernel> Maker<'_, K> {
    /// The solid between the first and the last of its sections, its faces
    /// named with `prefix`.
    fn between(&self, solid: &LevelSolid, prefix: &str, body: u32) -> Result<K::Shape, String> {
        let tolerance = (2.0 * solid.deviation).max(SEWING_TOLERANCE);
        let patches: Vec<SurfacePatch> = solid
            .surfaces
            .iter()
            .map(|surface| SurfacePatch {
                face: self.name(&format!("{prefix}{}", surface.name), body),
                ..self.patch(surface, body)
            })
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
        for (face, role) in solid.faces.iter().zip(["start", "end"]) {
            let loops: Vec<Loop> = face
                .loops
                .iter()
                .map(|one| self.named(one, [prefix, ""], body))
                .collect();
            let outline = outlined(loops)?;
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
            let name = self.name(&format!("{prefix}{role}"), body);
            for one in sheet {
                sheets.push(
                    self.kernel
                        .rename_faces(&one, "", &[(patch.clone(), name.clone())])
                        .map_err(kernel_error)?,
                );
            }
        }
        let sheets: Vec<&K::Shape> = sheets.iter().collect();
        let solid = self
            .kernel
            .stitch(&sheets, tolerance)
            .map_err(kernel_error)?;
        if matches!(self.kernel.body_kind(&solid), Ok(BodyKind::Solid)) {
            Ok(solid)
        } else {
            Err(
                "its surfaces do not close into a solid: change its thickness or its part of the \
                 chord"
                    .to_owned(),
            )
        }
    }

    /// `body` without `tool`; None where nothing is left.
    fn without(&self, body: K::Shape, tool: &K::Shape) -> Result<Option<K::Shape>, String> {
        let cut = self
            .kernel
            .boolean(BooleanOp::Cut, &[&body], tool)
            .map_err(kernel_error)?;
        if !cut.touched.first().copied().unwrap_or(false) {
            return Ok(Some(body));
        }
        self.one(cut.pieces.into_iter().map(|piece| piece.shape).collect())
    }

    /// Several pieces as one shape.
    fn one(&self, mut pieces: Vec<K::Shape>) -> Result<Option<K::Shape>, String> {
        match pieces.len() {
            0 => Ok(None),
            1 => Ok(Some(pieces.remove(0))),
            _ => self.united(&pieces).map(Some),
        }
    }

    /// `body`, which is over `span`, without the tools that reach it.
    fn cleared<'t>(
        &self,
        body: Option<K::Shape>,
        span: [f64; 2],
        tools: impl Iterator<Item = &'t Tool<K::Shape>>,
    ) -> Result<Option<K::Shape>, String>
    where
        K::Shape: 't,
    {
        let mut body = body;
        for tool in tools.filter(|tool| reaches(span, tool.span)) {
            let Some(shape) = body.take() else {
                break;
            };
            body = self.without(shape, &tool.shape)?;
        }
        Ok(body)
    }

    /// Runs as one solid.
    fn runs(&self, runs: &[Run], prefix: &str, body: u32) -> Result<K::Shape, String> {
        let mut made = runs
            .iter()
            .enumerate()
            .map(|(i, run)| self.run(run, prefix, &run_suffix(i), body))
            .collect::<Result<Vec<_>, _>>()?;
        match made.len() {
            1 => Ok(made.remove(0)),
            _ => self.united(&made),
        }
    }

    /// The tools that the parts of a half need.
    pub fn tools(&self, fit: &Fit) -> Result<Tools<K::Shape>, String> {
        let mut tools = Tools {
            openings: Vec::new(),
            recesses: Vec::new(),
            sockets: Vec::new(),
        };
        for one in &fit.parts.controls {
            let body = one.named.body;
            tools.openings.push(Tool {
                span: one.control.span,
                shape: self
                    .between(&one.control.opening, "opening_", body)
                    .map_err(|e| format!("{}: {e}", one.named.name))?,
            });
            for (i, hinge) in one.control.hinges.iter().enumerate() {
                tools.recesses.push(Tool {
                    span: span_of(&hinge.fixed_recess),
                    shape: self.runs(&hinge.fixed_recess, &format!("recess{}_", i + 1), body)?,
                });
            }
        }
        for joint in &fit.parts.joints {
            for (i, (member, clearance)) in (0..).zip(&joint.sockets) {
                let body = BodyOf::Part {
                    class: PartClass::Joint,
                    number: joint.number,
                    panel: 0,
                    piece: i,
                    mirrored: fit.half.mirrored,
                }
                .number()?;
                let runs = member.cleared(*clearance);
                tools.sockets.push(Tool {
                    span: span_of(&runs),
                    shape: self.runs(&runs, "socket_", body)?,
                });
            }
        }
        Ok(tools)
    }

    /// What of a flat or a conforming rib the skins on a part of the chord,
    /// the control surfaces beside it and their hinges leave.
    pub fn rib_with_seats(
        &self,
        wing: &Wing,
        rib: &Rib,
        (fit, settings, tools): (&Fit, &Settings, &Tools<K::Shape>),
    ) -> Result<K::Shape, String> {
        const NOTHING: &str =
            "nothing is left of a rib under the skins and beside the control surfaces";
        let body = rib.place.body;
        let mut shape = self.rib(wing, rib)?;
        // From where to where it is along the span, as it may lean.
        let half = 0.5 * rib.seat.thickness * rib.seat.normal[2].abs();
        let span = drawn(&rib.outline.segments)
            .into_iter()
            .map(|p| rib.outline.plane.point(p)[2])
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], z| {
                [low.min(z - half), high.max(z + half)]
            });
        for spec in &settings.built.skins {
            let seats = skins::seats(wing, &settings.panels, spec, &fit.parts.guides, span)?;
            for seat in &seats {
                let tool = self.between(seat, &format!("skin{}_", spec.number), body)?;
                shape = self.without(shape, &tool)?.ok_or(NOTHING)?;
            }
        }
        let beside = rib
            .seats
            .beside
            .iter()
            .filter_map(|i| tools.openings.get(*i));
        self.cleared(Some(shape), span, beside.chain(&tools.recesses))?
            .ok_or_else(|| NOTHING.to_owned())
    }

    /// A spar's member with the recesses of hinges in it.
    pub fn spar_with_recesses(
        &self,
        shape: K::Shape,
        member: &Member,
        tools: &Tools<K::Shape>,
    ) -> Result<K::Shape, String> {
        self.cleared(Some(shape), span_of(&member.runs), tools.recesses.iter())?
            .ok_or_else(|| "nothing is left of a spar beside a hinge".to_owned())
    }

    /// The solid of a piece of edge stock; None where a control surface
    /// takes all of it.
    pub fn edge(
        &self,
        wing: &Wing,
        edge: &EdgeBody,
        section: Option<&[NamedSegment]>,
        (fit, settings, tools): (&Fit, &Settings, &Tools<K::Shape>),
    ) -> Result<Option<K::Shape>, String> {
        let piece = &edge.piece;
        let body = edge.named.body;
        let within = self.between(&piece.within, "", body)?;
        let bar = match (&piece.bar, section) {
            (Some(bar), _) => Some(self.runs(&bar.runs, "bar_", body)?),
            (None, Some(section)) if !section.is_empty() => {
                Some(self.sketched_bar(wing, edge, section)?)
            }
            _ => None,
        };
        let mut shape = match bar {
            None => Some(within),
            Some(bar) => {
                let common = self
                    .kernel
                    .boolean(BooleanOp::Intersect, &[&within], &bar)
                    .map_err(kernel_error)?;
                self.one(common.pieces.into_iter().map(|p| p.shape).collect())?
            }
        };
        if shape.is_none() {
            return Err("its section lies outside the wing".to_owned());
        }
        let span = [piece.from, piece.to];
        for spec in &settings.built.skins {
            let seats = skins::seats(wing, &settings.panels, spec, &fit.parts.guides, span)?;
            for seat in &seats {
                let tool = self.between(seat, &format!("skin{}_", spec.number), body)?;
                if let Some(whole) = shape {
                    shape = self.without(whole, &tool)?;
                }
            }
        }
        shape = self.cleared(shape, span, tools.sockets.iter())?;
        if piece.side == EdgeSide::Leading {
            return Ok(shape);
        }
        self.cleared(shape, span, tools.openings.iter().chain(&tools.recesses))
    }

    /// A bar with a sketched section: the section at both ends, straight
    /// between them.
    fn sketched_bar(
        &self,
        wing: &Wing,
        edge: &EdgeBody,
        section: &[NamedSegment],
    ) -> Result<K::Shape, String> {
        const LOST: &str = "edge stock has no direction";
        let piece = &edge.piece;
        let [at, way] = piece.along.ok_or(LOST)?;
        let body = edge.named.body;
        // From the nose or the tail into the wing, and up.
        let plane = |z: f64, origin: [f64; 3]| -> Result<Plane, String> {
            let [nose, tail] = [0.0, 1.0].map(|ratio| wing.chord_point(z, ratio));
            let aft = sub(tail, nose);
            let long = norm(aft);
            if long <= 0.0 {
                return Err(LOST.to_owned());
            }
            let aft = aft.map(|v| v / long);
            let up = [-aft[1], aft[0], 0.0];
            Ok(Plane {
                origin,
                x_axis: match piece.side {
                    EdgeSide::Leading => aft,
                    EdgeSide::Trailing => aft.map(|v| -v),
                },
                y_axis: up,
            })
        };
        let far = std::array::from_fn(|i| at[i] + way[i]);
        let planes = [plane(piece.from, at)?, plane(piece.to, far)?];
        let loops = || vec![self.named(section, ["bar_", ""], body)];
        self.ruled(
            planes.map(|plane| self.site.frame(&plane)),
            [loops(), loops()],
            [self.name("bar_start", body), self.name("bar_end", body)],
        )
    }

    /// The solid of a skin; None where the control surfaces take all of it.
    pub fn skin(
        &self,
        skin: &SkinBody,
        (fit, settings, tools): (&Fit, &Settings, &Tools<K::Shape>),
    ) -> Result<Option<K::Shape>, String> {
        let piece = &skin.piece;
        let body = skin.named.body;
        let span = [piece.from, piece.to];
        let mut shape = Some(self.between(&piece.body, "", body)?);
        if let Some(hollow) = &piece.hollow {
            let inside = self.between(hollow, "", body)?;
            if let Some(whole) = shape {
                shape = self.without(whole, &inside)?;
            }
            // The spars go through the walls at its ends.
            for spar in &fit.spars {
                let clearance = settings.cutout(spar.member.spar, &[]).clearance;
                let runs = spar.member.cleared(clearance);
                let across = span_of(&runs);
                let walls = [
                    [piece.from, hollow.faces[0].plane.origin[2]],
                    [hollow.faces[1].plane.origin[2], piece.to],
                ];
                if !walls.iter().any(|wall| reaches(across, *wall)) {
                    continue;
                }
                let tool = self.runs(&runs, &format!("spar{}_", spar.member.spar), body)?;
                if let Some(whole) = shape {
                    shape = self.without(whole, &tool)?;
                }
            }
        }
        self.cleared(
            shape,
            span,
            tools
                .sockets
                .iter()
                .chain(&tools.openings)
                .chain(&tools.recesses),
        )
    }

    /// Something of a control surface where it stands: turned about its
    /// hinge line by the neutral angle.
    fn turned(&self, control: &ControlBody, shape: K::Shape) -> Result<K::Shape, String> {
        let angle = control.spec.neutral;
        if angle == 0.0 {
            return Ok(shape);
        }
        // Seen along the axis outwards x turns to y, which is up: down is the
        // turn against it. On the side against the root's normal the wing's
        // coordinates are a mirror image, and it is the other way round.
        let angle = if self.site.against { angle } else { -angle };
        let axis = control.control.axis.map(|p| self.site.point(p));
        let turn = Transform::rotation(axis[0], sub(axis[1], axis[0]), angle)
            .filter(|_| angle.abs() < PI)
            .ok_or("a control surface has no hinge line")?;
        self.kernel
            .transform_shape(&shape, &turn, None)
            .map_err(kernel_error)
    }

    /// The solid of a control surface with the recesses for its hinges.
    pub fn control(&self, control: &ControlBody) -> Result<K::Shape, String> {
        const NOTHING: &str = "nothing is left of a control surface beside its hinges";
        let body = control.named.body;
        let mut shape = self.between(&control.control.body, "", body)?;
        for (i, hinge) in control.control.hinges.iter().enumerate() {
            let tool = self.runs(
                &hinge.moving_recess,
                &format!("surface_recess{}_", i + 1),
                body,
            )?;
            shape = self.without(shape, &tool)?.ok_or(NOTHING)?;
        }
        self.turned(control, shape)
    }

    /// A hinge: the leaf on the wing, the leaf on the control and the pin,
    /// with the numbers `bodies`.
    pub fn hinge(
        &self,
        control: &ControlBody,
        hinge: &Hinge,
        bodies: [u32; 3],
    ) -> Result<[K::Shape; 3], String> {
        let leaf = |leaf: &Leaf, body: u32| -> Result<K::Shape, String> {
            let plates = self.runs(&leaf.plates, "plate_", body)?;
            let barrels = self.runs(&leaf.barrels, "barrel_", body)?;
            let whole = self.united(&[plates, barrels])?;
            let pin = self.run(&hinge.pin, "bore_", "", body)?;
            self.without(whole, &pin)?
                .ok_or_else(|| "nothing is left of a hinge round its pin".to_owned())
        };
        Ok([
            leaf(&hinge.fixed, bodies[0])?,
            self.turned(control, leaf(&hinge.moving, bodies[1])?)?,
            self.run(&hinge.pin, "", "", bodies[2])?,
        ])
    }
}
