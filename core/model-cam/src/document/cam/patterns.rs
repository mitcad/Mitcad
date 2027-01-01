// SPDX-License-Identifier: MIT
//! Toolpath patterns in a setup's program (PT1, docs/cam.md "Toolpath
//! patterns", `crate::cam::pattern`): the program of a setup with
//! patterns has every copy of their operations ([`Document::cam_program`]),
//! each program operation's place says which operation and which copy it
//! is ([`ProgramPlace`]), and the stock the simulation starts from has a
//! copy of the setup's stock at every copy ([`Document::cam_stock_places`]),
//! turned with it, so the post, the simulation, the run-alone check (LK0)
//! and the machine check all see the copies. A setup without patterns: as
//! before.
//!
//! A direction or an axis picked in the design (mitcad#7227) is found where
//! the setup's work axes are known; while it is gone the pattern says so and
//! its operations fail with its words. An operation's own toolpath does not
//! follow where the copies are, but for the few that look around them
//! ([`CamPatternsOps::cam_copies_fingerprint`]).

#[allow(unused_imports)]
use crate::ops::*;

use super::super::Document;
use super::simulate::mesh_deviation;
use super::{SetupFrame, SetupRun};
use crate::cam::Stock;
use crate::cam::engine::TriMesh;
use crate::cam::engine::pattern::CopyPlace;
use crate::cam::engine::stock::{Grid, HeightMap};
use crate::cam::outline::WorkFrame;
use crate::cam::pattern::{
    CamPattern, CamPatternAxis, CamPatternDirection, CamPatternKind, CopyCount, auto_spacing,
};
use crate::cam::{CamOperation, CamSetup, CamValue, OperationKind, ValueKind, engine};
use crate::fingerprint::Fingerprint;
use crate::kernel::Kernel;
use mitcad_vec3::unit_above;
use serde_json::json;

/// Where an operation of a setup's program comes from: the setup's
/// operation (`id`) and, for a pattern's, its copy (1: as it is).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProgramPlace {
    pub id: u32,
    pub copy: Option<u32>,
}

/// Places within this (mm, degrees) are one.
const SAME_PLACE: f64 = 1e-6;

/// How far a picked direction may lean out of the work XY, and an axis from
/// the work Z (the sine of the angle).
const LEANS: f64 = 1e-5;

const NO_DIRECTION: [&str; 2] = [
    "Direction 1 cannot be found: pick a straight edge, a sketch line, an axis or a flat face again.",
    "Direction 2 cannot be found: pick a straight edge, a sketch line, an axis or a flat face again.",
];
const SLANTED_DIRECTION: [&str; 2] = [
    "Direction 1 is slanted: pick one that lies across the work Z.",
    "Direction 2 is slanted: pick one that lies across the work Z.",
];
const NO_AXIS: &str = "The axis cannot be found: pick a round edge, a cylinder's face, an axis or \
                       a point again.";
const SLANTED_AXIS: &str = "The axis is slanted: pick one that stands along the work Z.";

const NOT_WHOLE: [&str; 2] = [
    "The quantity must be a whole number of copies, 1 or more.",
    "The second quantity must be a whole number of copies, 1 or more.",
];

/// Where a pattern's directions and axis are now, in the work X and Y.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PatternPlaces {
    /// Its first and second direction: none round a circle.
    pub directions: Vec<[f64; 2]>,
    /// Where the axis of a circle stands (while the setup's frame is not
    /// known, only checked: the work zero).
    pub center: Option<[f64; 2]>,
}

/// A patterned stock's map has at most this many times the nodes a single
/// stock's has: more copies spread them thinner.
const MORE_NODES: usize = 4;

/// A point where a copy has it.
pub(super) fn placed_point(at: impl Fn([f64; 2]) -> [f64; 2], p: [f64; 3]) -> [f64; 3] {
    let q = at([p[0], p[1]]);
    [q[0], q[1], p[2]]
}

/// A mesh with a copy at every place.
pub(super) fn placed_mesh(mesh: &TriMesh, places: &[CopyPlace]) -> TriMesh {
    // No pattern: the mesh as it is.
    if places == [CopyPlace::default()] {
        return mesh.clone();
    }
    let mut out = TriMesh {
        vertices: Vec::with_capacity(mesh.vertices.len() * places.len()),
        triangles: Vec::with_capacity(mesh.triangles.len() * places.len()),
    };
    for place in places {
        let base = out.vertices.len() as u32;
        let at = place.at();
        out.vertices
            .extend(mesh.vertices.iter().map(|p| placed_point(at, *p)));
        out.triangles
            .extend(mesh.triangles.iter().map(|t| t.map(|i| i + base)));
    }
    out
}

/// The box of a copy's stock as a closed mesh, turned with the copy.
pub(super) fn placed_box(place: CopyPlace, min: [f64; 3], max: [f64; 3]) -> TriMesh {
    let corners = place.corners([min[0], min[1]], [max[0], max[1]]);
    let vertices = [min[2], max[2]]
        .iter()
        .flat_map(|z| corners.iter().map(move |c| [c[0], c[1], *z]))
        .collect();
    let mut triangles = vec![[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]];
    for i in 0..4u32 {
        let j = (i + 1) % 4;
        triangles.push([i, j, j + 4]);
        triangles.push([i, j + 4, i + 4]);
    }
    TriMesh {
        vertices,
        triangles,
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamPatternsOps<K: Kernel> {
    /// Where a pattern's directions and axis are now: those in numbers as
    /// they are, those picked in the design where they are in the setup's
    /// work axes. Refused in words for a pick that is gone, a direction
    /// that does not lie in the work XY and an axis that does not stand
    /// along the work Z.
    fn cam_pattern_places(
        &self,
        setup: &CamSetup,
        pattern: &CamPattern,
        sf: Option<&SetupFrame>,
    ) -> Result<PatternPlaces, String>;

    /// Why an operation waits for its pattern: a direction or the axis
    /// picked for it is gone or slanted, the pattern named. None for an
    /// operation in no pattern, or in one whose picks are found.
    fn cam_waits_for_pattern(
        &self,
        setup: &CamSetup,
        operation: u32,
        sf: &SetupFrame,
    ) -> Option<String>;

    /// A pattern as the engine takes it: its picks found, its quantities,
    /// spacings and angle evaluated, a spacing left out the stock along the
    /// direction plus 10 mm (1 mm while the setup's frame is not known:
    /// only for checking the rest).
    fn cam_engine_pattern(
        &self,
        setup: &CamSetup,
        pattern: &CamPattern,
        sf: Option<&SetupFrame>,
    ) -> Result<engine::pattern::Pattern, String>;

    /// How many copies a pattern has now, the skipped ones too.
    fn cam_pattern_count(&self, setup: &CamSetup, pattern: &CamPattern) -> Result<u32, String>;

    /// The setup's patterns for where its design is not (a template): what
    /// they pick in the numbers it comes to now. A pick that cannot be
    /// worked out stays one ([`CamSetup::leave_pattern_picks`]).
    fn cam_patterns_in_numbers(&self, setup: &CamSetup) -> Vec<CamPattern>;

    /// Adds what a pattern comes to now to its `row`: `copies` as they are
    /// cut, how many it has (`count`; along each direction `counts`), its
    /// `spacings` and `directions`, or its `center` and `angle`, and a
    /// `warning` where the copies' stock overlaps; or its `error`.
    fn cam_pattern_row(
        &self,
        setup: &CamSetup,
        pattern: &CamPattern,
        sf: &SetupFrame,
        row: &mut serde_json::Value,
    );

    /// What of the patterns' places the toolpath of `op` follows, into its
    /// fingerprint: its own pattern's picks being gone; for a drilling, a
    /// Trace and a Deburr that look for room around them at every copy,
    /// where the copies are. No other operation follows them, so that a
    /// quantity or a spacing changes the program and leaves the toolpaths.
    fn cam_copies_fingerprint(
        &self,
        setup: &CamSetup,
        sf: &Result<SetupFrame, String>,
        op: &CamOperation,
        f: &mut Fingerprint,
    );

    /// The pattern that cuts `earlier` at places `op` after it is not cut
    /// at: `op` itself is outside it.
    fn cam_pattern_before<'a>(
        setup: &'a CamSetup,
        op: &CamOperation,
        earlier: &CamOperation,
    ) -> Option<&'a CamPattern>;

    /// What `earlier`, computed as `made`, has cut when `op` starts: at
    /// every copy of the pattern it is in without `op`; once, for each copy
    /// of `op` its own, where both are in it (mitcad#6616).
    fn cam_cut_before(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        earlier: &CamOperation,
        made: engine::ProgramOp,
    ) -> Result<Vec<engine::ProgramOp>, String>;

    /// Where the copies of [`Self::cam_cut_before`] are, for the
    /// fingerprint of `op`: None for one cut once.
    fn cam_places_before(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        earlier: &CamOperation,
    ) -> Option<Result<Vec<CopyPlace>, String>>;

    /// Where the setup's stock is on the table: at its own place, and at
    /// every copy its patterns cut (suppressed patterns and skipped copies
    /// have none). Its own place alone without patterns.
    fn cam_stock_places(&self, setup: &CamSetup, sf: &SetupFrame)
    -> Result<Vec<CopyPlace>, String>;

    /// Where the copy `place` of a pattern's operation is; the operation's
    /// own place for one without a copy.
    fn cam_place_of(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        place: &ProgramPlace,
    ) -> Result<CopyPlace, String>;

    /// The setup's stock before the cut as the simulation starts from it
    /// (S4, LK0, the player): [`Self::cam_stock_map`] with a copy of the
    /// stock at every copy of its patterns, on a grid over them all.
    fn cam_stock_map_placed(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        finest: f64,
        max_nodes: usize,
    ) -> Result<HeightMap, String>;

    /// The program of a computed setup with each operation's place;
    /// refused when an operation failed. A pattern's operations (those
    /// of the run: Post Process of some posts their copies) are written
    /// as the pattern orders them, copy after copy.
    fn cam_program_placed(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
    ) -> Result<(engine::Program, Vec<ProgramPlace>), String>;

    /// The program Generate's and `cam_toolpaths`' checks see
    /// (mitcad#5405): the operations that computed, a failed one left out
    /// as a suppressed one is (its place kept for the manual G-code after
    /// it), and whether the checks see part of the setup's program only
    /// (`partial`: an operation failed, or the program cannot be built for
    /// another reason, such as a pattern's refusal). A setup's own failure
    /// (its work frame, no machine) is the setup's error, not partial
    /// checks; no program to build when no operation computed and none
    /// failed (all suppressed, none at all) is not either.
    fn cam_checks_program(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
    ) -> (Option<(engine::Program, Vec<ProgramPlace>)>, bool);

    /// [`Self::cam_program_placed`], or with a failed operation left out
    /// (`leave_failed`, [`Self::cam_checks_program`]).
    fn cam_program_built(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
        leave_failed: bool,
    ) -> Result<(engine::Program, Vec<ProgramPlace>), String>;

    /// The machine check's and run-alone check's findings of a setup with
    /// patterns (PT1) told by the setup's operations as without them: a
    /// finding's `operation` (its program index) becomes the operation's
    /// index among those computed, with `copy`. Without copies: as they are.
    fn cam_findings_of_copies(
        findings: &mut serde_json::Value,
        places: &[ProgramPlace],
        run: &SetupRun<'_>,
    );

    /// The program of a computed setup ([`Self::cam_program_placed`]).
    fn cam_program(&self, setup: &CamSetup, run: &SetupRun<'_>) -> Result<engine::Program, String>;
}

impl<K: Kernel> CamPatternsOps<K> for Document<K> {
    fn cam_pattern_places(
        &self,
        setup: &CamSetup,
        pattern: &CamPattern,
        sf: Option<&SetupFrame>,
    ) -> Result<PatternPlaces, String> {
        if !pattern.kind.is_picked() {
            return Ok(match &pattern.kind {
                CamPatternKind::Linear { direction, .. } => PatternPlaces {
                    directions: numbers(direction).into_iter().collect(),
                    center: None,
                },
                CamPatternKind::Grid {
                    direction,
                    direction2,
                    ..
                } => PatternPlaces {
                    directions: numbers(direction)
                        .into_iter()
                        .chain(numbers(direction2))
                        .collect(),
                    center: None,
                },
                CamPatternKind::Circular { axis, .. } => PatternPlaces {
                    directions: Vec::new(),
                    center: match axis {
                        CamPatternAxis::Numbers(at) => Some(*at),
                        CamPatternAxis::Picked(_) => None,
                    },
                },
            });
        }
        let frame = match sf {
            Some(sf) => sf.frame,
            None => {
                let [x, y, z] = self.cam_work_axes(&setup.wcs)?;
                WorkFrame {
                    origin: [0.0; 3],
                    x,
                    y,
                    z,
                }
            }
        };
        let direction = |d: &CamPatternDirection, which: usize| -> Result<[f64; 2], String> {
            let p = match d {
                CamPatternDirection::Numbers(d) => return Ok(*d),
                CamPatternDirection::Picked(p) => p,
            };
            let (along, _) = self
                .cam_direction(&p.at, &p.occurrence, true)
                .ok_or(NO_DIRECTION[which])?;
            let along = unit_above(along, 1e-12).ok_or(NO_DIRECTION[which])?;
            let [x, y, z] = frame.direction(along);
            if z.abs() > LEANS {
                return Err(SLANTED_DIRECTION[which].to_owned());
            }
            Ok(if p.flip { [-x, -y] } else { [x, y] })
        };
        match &pattern.kind {
            CamPatternKind::Linear { direction: d, .. } => Ok(PatternPlaces {
                directions: vec![direction(d, 0)?],
                center: None,
            }),
            CamPatternKind::Grid {
                direction: d,
                direction2,
                ..
            } => Ok(PatternPlaces {
                directions: vec![direction(d, 0)?, direction(direction2, 1)?],
                center: None,
            }),
            CamPatternKind::Circular { axis, .. } => {
                let center = match axis {
                    CamPatternAxis::Numbers(at) => *at,
                    CamPatternAxis::Picked(p) => {
                        // An axis stands along the work Z; through a point
                        // one along it is taken. (The wall a modelled thread
                        // took whole is an axis too, mitcad#7497.)
                        if let Some((along, _)) = self.cam_direction(&p.at, &p.occurrence, false) {
                            let along = unit_above(along, 1e-12).ok_or(NO_AXIS)?;
                            let [x, y, _] = frame.direction(along);
                            if x.hypot(y) > LEANS {
                                return Err(SLANTED_AXIS.to_owned());
                            }
                        }
                        let at = self.cam_point(&p.at, &p.occurrence).map_err(|_| NO_AXIS)?;
                        let [x, y, _] = frame.to_work(at);
                        if sf.is_some() { [x, y] } else { [0.0, 0.0] }
                    }
                };
                Ok(PatternPlaces {
                    directions: Vec::new(),
                    center: Some(center),
                })
            }
        }
    }

    fn cam_waits_for_pattern(
        &self,
        setup: &CamSetup,
        operation: u32,
        sf: &SetupFrame,
    ) -> Option<String> {
        let pattern = setup.copied_with(operation)?;
        self.cam_pattern_places(setup, pattern, Some(sf))
            .err()
            .map(|e| format!("{}: {e}", pattern.name))
    }

    fn cam_engine_pattern(
        &self,
        setup: &CamSetup,
        pattern: &CamPattern,
        sf: Option<&SetupFrame>,
    ) -> Result<engine::pattern::Pattern, String> {
        let places = self.cam_pattern_places(setup, pattern, sf)?;
        let along = |k: usize| places.directions.get(k).copied().unwrap_or_default();
        let count = |count: &CopyCount, which: usize| -> Result<u32, String> {
            let value = match count {
                CopyCount::Number(n) => return Ok(*n),
                CopyCount::Value(value) => value.evaluate(self.parameters(), ValueKind::Number)?,
            };
            if value < 1.0 || (value - value.round()).abs() > 1e-9 {
                return Err(NOT_WHOLE[which].to_owned());
            }
            // (Too many are refused by the engine.)
            Ok(value.round().min(f64::from(u32::MAX)) as u32)
        };
        let spacing = |value: &Option<CamValue>, direction: [f64; 2]| {
            Ok::<f64, String>(match self.cam_value(value, ValueKind::Length)? {
                Some(v) => v,
                None => sf.map_or(1.0, |sf| {
                    auto_spacing(direction, sf.stock_min, sf.stock_max)
                }),
            })
        };
        let kind = match &pattern.kind {
            CamPatternKind::Linear {
                direction: _,
                count: n,
                spacing: s,
            } => engine::pattern::PatternKind::Linear {
                direction: along(0),
                count: count(n, 0)?,
                spacing: spacing(s, along(0))?,
            },
            CamPatternKind::Grid {
                direction: _,
                count: n,
                spacing: s,
                direction2: _,
                count2,
                spacing2,
            } => engine::pattern::PatternKind::Grid {
                direction: along(0),
                count: count(n, 0)?,
                spacing: spacing(s, along(0))?,
                direction2: along(1),
                count2: count(count2, 1)?,
                spacing2: spacing(spacing2, along(1))?,
            },
            CamPatternKind::Circular {
                axis: _,
                count: n,
                angle,
                rotate_copies,
            } => engine::pattern::PatternKind::Circular {
                center: places.center.unwrap_or_default(),
                count: count(n, 0)?,
                angle: self.cam_value(angle, ValueKind::Angle)?.unwrap_or(360.0),
                rotate: *rotate_copies,
                // The stock's center goes round where the copies only move.
                about: sf.map_or([0.0, 0.0], |sf| {
                    [0, 1].map(|k| (sf.stock_min[k] + sf.stock_max[k]) / 2.0)
                }),
            },
        };
        Ok(engine::pattern::Pattern {
            kind,
            order: pattern.order,
            skipped: pattern.skipped.clone(),
            work_offsets: pattern.work_offsets,
        })
    }

    fn cam_place_of(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        place: &ProgramPlace,
    ) -> Result<CopyPlace, String> {
        let Some(number) = place.copy else {
            return Ok(CopyPlace::default());
        };
        let pattern = setup
            .pattern_of(place.id)
            .map(|p| &setup.patterns[p])
            .ok_or_else(String::new)?;
        Ok(self
            .cam_engine_pattern(setup, pattern, Some(sf))?
            .copies()
            .map_err(|e| e.message)?
            .iter()
            .find(|c| c.number == number)
            .ok_or_else(String::new)?
            .place())
    }

    fn cam_pattern_count(&self, setup: &CamSetup, pattern: &CamPattern) -> Result<u32, String> {
        self.cam_engine_pattern(setup, pattern, None)
            .and_then(|p| p.validate().map(|()| p.count()).map_err(|e| e.message))
            .map_err(|e| format!("{}: {e}", pattern.name))
    }

    fn cam_patterns_in_numbers(&self, setup: &CamSetup) -> Vec<CamPattern> {
        let mut patterns = setup.patterns.clone();
        if patterns.iter().any(|p| p.kind.is_picked())
            && let Ok(sf) = self.cam_setup_frame(setup)
        {
            for pattern in patterns.iter_mut().filter(|p| p.kind.is_picked()) {
                if let Ok(made) = self.cam_engine_pattern(setup, pattern, Some(&sf)) {
                    pattern.kind.put_in_numbers(&made.kind);
                }
            }
        }
        patterns
    }

    fn cam_pattern_row(
        &self,
        setup: &CamSetup,
        pattern: &CamPattern,
        sf: &SetupFrame,
        row: &mut serde_json::Value,
    ) {
        use engine::pattern::PatternKind;
        let made = self
            .cam_engine_pattern(setup, pattern, Some(sf))
            .and_then(|p| p.copies().map_err(|e| e.message).map(|c| (p, c)));
        let (made, copies) = match made {
            Ok(made) => made,
            Err(e) => {
                row["error"] = json!(e);
                row["copies"] = json!([]);
                return;
            }
        };
        row["count"] = json!(made.count());
        let mut warning = "The copies are closer than the stock is wide: their stock overlaps. \
                           Make the spacing at least the stock's size.";
        match made.kind {
            PatternKind::Linear {
                direction,
                count,
                spacing,
            } => {
                row["counts"] = json!([count]);
                row["spacings"] = json!([spacing]);
                row["directions"] = json!([direction]);
            }
            PatternKind::Grid {
                direction,
                count,
                spacing,
                direction2,
                count2,
                spacing2,
            } => {
                row["counts"] = json!([count, count2]);
                row["spacings"] = json!([spacing, spacing2]);
                row["directions"] = json!([direction, direction2]);
            }
            PatternKind::Circular {
                center,
                count,
                angle,
                ..
            } => {
                row["counts"] = json!([count]);
                row["center"] = json!(center);
                row["angle"] = json!(angle);
                warning = "The copies' stock overlaps: use fewer copies, a larger angle or an \
                           axis farther from the stock.";
            }
        }
        // Copies closer than the stock's size: their stock overlaps (a
        // warning, not refused).
        let corner = |p: [f64; 3]| [p[0], p[1]];
        let (lo, hi) = (corner(sf.stock_min), corner(sf.stock_max));
        let overlaps = match sf.round_bar() {
            // An upright bar's box overlaps before the bar does.
            Some(bar) if bar.axis == 2 => engine::pattern::round_stock_overlaps(
                &copies,
                [0, 1].map(|k| f64::midpoint(lo[k], hi[k])),
                2.0 * bar.radius(),
            ),
            _ => engine::pattern::stock_overlaps(&copies, lo, hi),
        };
        if overlaps {
            row["warning"] = json!(warning);
        }
        row["copies"] = json!(copies);
    }

    fn cam_copies_fingerprint(
        &self,
        setup: &CamSetup,
        sf: &Result<SetupFrame, String>,
        op: &CamOperation,
        f: &mut Fingerprint,
    ) {
        // (Without a frame its error stands for all of it.)
        let Ok(sf) = sf else {
            return;
        };
        if let Some(waits) = self.cam_waits_for_pattern(setup, op.id, sf) {
            f.str(&waits);
        }
        let fixtures = !setup.fixtures.is_empty();
        // Room for the tool between holes, or letters. Over a box of stock
        // with nothing else on the table the box itself decides: the copies'
        // are as high, and no nearer than the one the tool is over.
        let hops = match op.kind {
            OperationKind::Drill { .. } => {
                sf.clamp_z.is_none()
                    && (fixtures
                        || matches!(setup.stock, Stock::Body { .. } | Stock::Round { .. })
                        || !self.cam_outlines(op, sf).is_ok_and(|found| {
                            found.points.iter().all(|p| {
                                (0..2).all(|k| (sf.stock_min[k]..=sf.stock_max[k]).contains(&p[k]))
                            })
                        }))
            }
            OperationKind::Trace { .. } => fixtures,
            OperationKind::Texture { .. } => true,
            _ => false,
        };
        let clears = fixtures && matches!(op.kind, OperationKind::Deburr { .. });
        // A face mill comes down clear of the stock at every copy
        // (mitcad#8001).
        let face_mill = matches!(op.kind, OperationKind::Facing { .. })
            && setup
                .machine
                .as_deref()
                .and_then(|m| self.state().cam.machine(m))
                .and_then(|m| m.tools.get(op.tool))
                .is_some_and(|t| matches!(t.shape, crate::cam::ToolKind::FaceMill { .. }));
        if hops || clears || face_mill {
            let own = self.cam_own_places(setup, sf, op);
            let stock = (hops || face_mill).then(|| self.cam_stock_places(setup, sf));
            let _ = serde_json::to_writer(f, &(own, stock));
        }
    }

    fn cam_pattern_before<'a>(
        setup: &'a CamSetup,
        op: &CamOperation,
        earlier: &CamOperation,
    ) -> Option<&'a CamPattern> {
        setup
            .copied_with(earlier.id)
            .filter(|p| !p.operations.contains(&op.id))
    }

    fn cam_cut_before(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        earlier: &CamOperation,
        made: engine::ProgramOp,
    ) -> Result<Vec<engine::ProgramOp>, String> {
        let Some(pattern) = Self::cam_pattern_before(setup, op, earlier) else {
            return Ok(vec![made]);
        };
        let copies = self
            .cam_engine_pattern(setup, pattern, Some(sf))?
            .copies()
            .map_err(|e| format!("{}: {}", pattern.name, e.message))?;
        Ok(copies
            .iter()
            .map(|copy| engine::ProgramOp {
                toolpath: engine::pattern::placed(&made.toolpath, copy.place()),
                ..made.clone()
            })
            .collect())
    }

    fn cam_places_before(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        earlier: &CamOperation,
    ) -> Option<Result<Vec<CopyPlace>, String>> {
        let pattern = Self::cam_pattern_before(setup, op, earlier)?;
        Some(
            self.cam_engine_pattern(setup, pattern, Some(sf))
                .and_then(|p| p.copies().map_err(|e| e.message))
                .map(|copies| copies.iter().map(|c| c.place()).collect()),
        )
    }

    fn cam_stock_places(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
    ) -> Result<Vec<CopyPlace>, String> {
        let mut places = vec![CopyPlace::default()];
        for pattern in setup.patterns.iter().filter(|p| !p.suppressed) {
            let copies = self
                .cam_engine_pattern(setup, pattern, Some(sf))
                .and_then(|p| p.copies().map_err(|e| e.message))
                .map_err(|e| format!("{}: {e}", pattern.name))?;
            for copy in copies {
                let place = copy.place();
                if !places.iter().any(|p| p.is_near(&place, SAME_PLACE)) {
                    places.push(place);
                }
            }
        }
        Ok(places)
    }

    fn cam_stock_map_placed(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        finest: f64,
        max_nodes: usize,
    ) -> Result<HeightMap, String> {
        let places = self.cam_stock_places(setup, sf)?;
        if places.len() == 1 {
            return self.cam_stock_map(setup, sf, finest, max_nodes);
        }
        let (lo, hi) = (sf.stock_min, sf.stock_max);
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for place in &places {
            for corner in place.corners([lo[0], lo[1]], [hi[0], hi[1]]) {
                for k in 0..2 {
                    min[k] = min[k].min(corner[k]);
                    max[k] = max[k].max(corner[k]);
                }
            }
        }
        let grid = Grid::for_stock(
            min,
            max,
            finest,
            max_nodes.saturating_mul(places.len().min(MORE_NODES)),
        );
        Ok(match &setup.stock {
            Stock::Body { body, occurrence } => {
                let placed = self.cam_body_placed(&crate::cam::CamBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                })?;
                let mesh = self.cam_part_mesh(&[placed], sf, mesh_deviation(&grid))?;
                HeightMap::top_of_mesh(grid, lo[2], &placed_mesh(&mesh, &places))
            }
            Stock::Round { .. } => {
                let bar = sf.round_bar().ok_or(super::turning::ROUND_ON_LATHE)?;
                HeightMap::of_bar(grid, &bar, &places)
            }
            _ => {
                // A box at every copy.
                let mut map = HeightMap::flat(grid, lo[2], lo[2]);
                let (turned, moved): (Vec<CopyPlace>, Vec<CopyPlace>) =
                    places.iter().copied().partition(CopyPlace::turns);
                for place in moved {
                    let s = place.shift;
                    let (Some((i0, i1)), Some((j0, j1))) = (
                        grid.span(0, lo[0] + s[0], hi[0] + s[0]),
                        grid.span(1, lo[1] + s[1], hi[1] + s[1]),
                    ) else {
                        continue;
                    };
                    for j in j0..=j1 {
                        for i in i0..=i1 {
                            let k = grid.index(i, j);
                            map.z[k] = map.z[k].max(hi[2]);
                        }
                    }
                }
                if !turned.is_empty() {
                    // The turned boxes from above.
                    let mut boxes = TriMesh::default();
                    for place in turned {
                        let base = boxes.vertices.len() as u32;
                        let one = placed_box(place, lo, hi);
                        boxes.vertices.extend(one.vertices);
                        boxes
                            .triangles
                            .extend(one.triangles.iter().map(|t| t.map(|i| i + base)));
                    }
                    let seen = HeightMap::top_of_mesh(grid, lo[2], &boxes);
                    for (z, turned) in map.z.iter_mut().zip(seen.z) {
                        *z = z.max(turned);
                    }
                }
                map
            }
        })
    }

    fn cam_program_placed(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
    ) -> Result<(engine::Program, Vec<ProgramPlace>), String> {
        self.cam_program_built(setup, run, false)
    }

    fn cam_checks_program(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
    ) -> (Option<(engine::Program, Vec<ProgramPlace>)>, bool) {
        if run.frame.is_err() || run.machine.is_none() {
            return (self.cam_program_placed(setup, run).ok(), false);
        }
        let failed = run
            .operations
            .iter()
            .any(|c| matches!(c.result, Some(Err(_))));
        match self.cam_program_built(setup, run, true) {
            Ok(built) => (Some(built), failed),
            Err(_) => {
                let computed = run
                    .operations
                    .iter()
                    .any(|c| matches!(c.result, Some(Ok(_))));
                (None, failed || computed)
            }
        }
    }

    fn cam_program_built(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
        leave_failed: bool,
    ) -> Result<(engine::Program, Vec<ProgramPlace>), String> {
        let sf = run.frame.as_ref().map_err(Clone::clone)?;
        let mut program = engine::Program::new(&setup.name, sf.safe_z);
        program.notes.clone_from(&setup.notes);
        program.work_offset = setup.work_offset;
        let mut places: Vec<ProgramPlace> = Vec::new();
        if !setup.patterns.is_empty() {
            setup.check_patterns_together()?;
            rest_within_patterns(&self.state().cam, setup)?;
        }
        // Where each operation's end is in the program: the operations
        // written by then (a suppressed one where it would be; a pattern's
        // after its last copy).
        let mut written_after: Vec<(u32, usize)> = Vec::new();
        let ops = &run.operations;
        let mut i = 0;
        while i < ops.len() {
            let pattern = setup
                .pattern_of(ops[i].id)
                .map(|p| &setup.patterns[p])
                .filter(|p| !p.suppressed);
            let Some(pattern) = pattern else {
                let computed = &ops[i];
                match &computed.result {
                    None => {}
                    Some(Err(_)) if leave_failed => {}
                    Some(Ok(op)) => {
                        program.operations.push(op.program.clone());
                        places.push(ProgramPlace {
                            id: computed.id,
                            copy: None,
                        });
                    }
                    Some(Err(e)) => return Err(format!("{}: {e}", computed.name)),
                }
                written_after.push((computed.id, program.operations.len()));
                i += 1;
                continue;
            };
            // The pattern's operations of the run, in the setup's order.
            let mut members: Vec<(u32, engine::ProgramOp)> = Vec::new();
            let mut ids: Vec<u32> = Vec::new();
            while i < ops.len() && pattern.operations.contains(&ops[i].id) {
                let computed = &ops[i];
                match &computed.result {
                    None => {}
                    Some(Err(_)) if leave_failed => {}
                    Some(Ok(op)) => members.push((computed.id, op.program.clone())),
                    Some(Err(e)) => return Err(format!("{}: {e}", computed.name)),
                }
                ids.push(computed.id);
                i += 1;
            }
            // Ordered by tool (PT3): the members sorted first.
            if pattern.order == engine::pattern::PatternOrder::ByTool {
                members = super::sort::members_by_tool(setup, members);
            }
            if !members.is_empty() {
                let engine_pattern = self
                    .cam_engine_pattern(setup, pattern, Some(sf))
                    .map_err(|e| format!("{}: {e}", pattern.name))?;
                let member_ops: Vec<engine::ProgramOp> =
                    members.iter().map(|(_, op)| op.clone()).collect();
                let expanded = engine::pattern::expand(
                    &member_ops,
                    &engine_pattern,
                    sf.safe_z,
                    setup.work_offset,
                )
                .map_err(|e| format!("{}: {}", pattern.name, e.message))?;
                for patterned in expanded {
                    program.operations.push(patterned.op);
                    places.push(ProgramPlace {
                        id: members[patterned.member].0,
                        copy: Some(patterned.copy),
                    });
                }
            }
            for id in ids {
                // After the last of its copies (preserve order: the pattern's end).
                let last = places
                    .iter()
                    .rposition(|p| p.id == id)
                    .map_or(program.operations.len(), |k| k + 1);
                written_after.push((id, last));
            }
        }
        if program.operations.is_empty() {
            return Err("The setup has no operations to write.".to_owned());
        }
        // A mill setup's manual G-code (PT4), as a lathe setup's.
        for block in &setup.manual_code {
            let at = match block.after {
                None => 0,
                Some(after) => match written_after.iter().find(|(id, _)| *id == after) {
                    Some(&(_, at)) => at,
                    // Some of the setup's operations posted: a block after
                    // one left out is left out with it.
                    None if setup.operations.iter().any(|o| o.id == after) => continue,
                    None => {
                        return Err(format!(
                            "The manual G-code {} follows an operation the setup does not have.",
                            block.name
                        ));
                    }
                },
            };
            program.manual.push(engine::turning::ManualBlock {
                name: block.name.clone(),
                at,
                lines: block.lines(),
            });
        }
        // In the order they are written: by place, the setup's order at one.
        program.manual.sort_by_key(|b| b.at);
        if let Some(machine) = run.machine {
            super::thread_mill::same_thread_mills(&mut program, machine);
        }
        Ok((program, places))
    }

    fn cam_findings_of_copies(
        findings: &mut serde_json::Value,
        places: &[ProgramPlace],
        run: &SetupRun<'_>,
    ) {
        if places.iter().all(|p| p.copy.is_none()) {
            return;
        }
        let computed: Vec<u32> = run
            .operations
            .iter()
            .filter(|c| matches!(c.result, Some(Ok(_))))
            .map(|c| c.id)
            .collect();
        for finding in findings.as_array_mut().into_iter().flatten() {
            let Some(place) = finding
                .get("operation")
                .and_then(serde_json::Value::as_u64)
                .and_then(|k| places.get(k as usize))
            else {
                continue;
            };
            if let Some(index) = computed.iter().position(|id| *id == place.id) {
                finding["operation"] = serde_json::json!(index);
            }
            if let Some(copy) = place.copy {
                finding["copy"] = serde_json::json!(copy);
            }
        }
    }

    fn cam_program(&self, setup: &CamSetup, run: &SetupRun<'_>) -> Result<engine::Program, String> {
        self.cam_program_placed(setup, run).map(|(p, _)| p)
    }
}

/// A direction in numbers.
fn numbers(direction: &CamPatternDirection) -> Option<[f64; 2]> {
    match direction {
        CamPatternDirection::Numbers(d) => Some(*d),
        CamPatternDirection::Picked(_) => None,
    }
}

/// A rest machining in a pattern (PT1) works from what the operations it
/// follows left on copy 1: refused unless they are in the same pattern
/// too, so that every copy is cut by them first (never down into a copy's
/// uncut stock). Suppressed patterns, and operations, are not cut.
fn rest_within_patterns(cam: &crate::cam::CamState, setup: &CamSetup) -> Result<(), String> {
    for pattern in setup.patterns.iter().filter(|p| !p.suppressed) {
        for id in &pattern.operations {
            let Some(op) = setup
                .operations
                .iter()
                .find(|o| o.id == *id && !o.suppressed)
            else {
                continue;
            };
            let follows: Vec<&crate::cam::CamOperation> = match super::rest_upstream(cam, setup, op)
            {
                Ok(Some(found)) => found,
                // Its own error comes when it is computed.
                Err(_) => continue,
                Ok(None) => super::rest_previous(setup, op).into_iter().collect(),
            };
            if let Some(outside) = follows
                .iter()
                .find(|o| !o.suppressed && !pattern.operations.contains(&o.id))
            {
                return Err(format!(
                    "{} follows {}, which is not in the pattern {}: its copies would cut into \
                     uncut stock. Add {} to the pattern, or take {} out of it.",
                    op.name, outside.name, pattern.name, outside.name, op.name
                ));
            }
        }
    }
    Ok(())
}
