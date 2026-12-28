// SPDX-License-Identifier: MIT
//! A Swept Flange's chart (mitcad#6670): an open profile carried along the
//! edge path of a flat face, and the part of the blank it is formed from.
//!
//! **The section** is the profile on the sheet's front in coordinates
//! `[a, b]`: `a` outwards from the path in the face's plane, `b` behind the
//! front. It starts at `[0, 0]` or in the bend that starts there; the
//! material lies on the left of its direction.
//!
//! **The path** is made of runs ([`SweptRun`]) in the face's own chart, each
//! directed so that the face lies on its left: lines, arcs and other curves,
//! tangent from one to the next.
//!
//! **The chart** is the blank in the coordinates of the face's chart: the
//! flange laid flat beside the edge it is formed from, so that the two
//! charts together are the blank. Beside a straight run a point of the
//! section lies as far from the path as the profile is long to it, its arcs
//! at the longitudinal K-factor (`k_factor`). Where the path turns, no sheet
//! lays flat without stretching: there the blank keeps the area of the
//! formed flange's neutral surface, the K-factor across the turn being
//! `transverse_k_factor` (`core/model/src/sheet/folded/swept_map.rs` has the
//! map and its equations).

use serde::{Deserialize, Serialize};

use super::{BoundedCurve2, MaterialParity, PanelId, RolledPiece};
use crate::profile::SketchFrame;
use crate::transform::Transform;

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn both() -> [bool; 2] {
    [true, true]
}

fn is_both(v: &[bool; 2]) -> bool {
    *v == both()
}

/// A Swept Flange's panel. The feature builds the formed body itself; the
/// sheet construction takes this chart laid flat only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SweptEmbedding {
    /// The flat face whose edges the path runs along: its chart's
    /// coordinates are this chart's.
    pub base: PanelId,
    /// That face's front frame and material direction.
    pub front_frame: SketchFrame,
    pub front_to_back_sign: MaterialParity,
    pub thickness: f64,
    /// The section on the front, `from` and `to` along its developed length.
    pub pieces: Vec<RolledPiece>,
    /// The K-factor the section's arcs are developed at (longitudinal).
    pub k_factor: f64,
    /// The K-factor through the thickness where the path turns (transverse).
    pub transverse_k_factor: f64,
    pub runs: Vec<SweptRun>,
}

/// A run of a Swept Flange's path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SweptRun {
    /// The path's curve in the chart, its range in the path's direction.
    pub curve: BoundedCurve2,
    /// How far the run turns (radians): positive about a centre on the
    /// flange's side of the path (the flange is stretched there), negative
    /// about one on the face's side (shrunk); 0 for a line.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f64,
    /// The least and the greatest distance of the section, its thickness
    /// with it, from a turn's axis (at a curve's tightest place).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub inside: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub outside: f64,
    /// Whether the path goes on past the run's start and its end: there the
    /// blank meets the next run's without a step.
    #[serde(default)]
    pub continued: [bool; 2],
    /// An arc's: the part of the path the turn is laid flat over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<SweptSpread>,
}

/// The part of the path an arc's turn is laid flat over: the arc and a part
/// of the runs beside it, as much of each where both are straight, its lines
/// across the flange all running to one centre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SweptSpread {
    /// The centre, and its distance from the runs the part reaches along
    /// (from the arc where it reaches along none).
    pub centre: [f64; 2],
    pub radius: f64,
    /// The unit direction from the centre to where the part starts.
    pub start: [f64; 2],
    /// How far the part reaches along a straight run (mm).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lead: f64,
    /// Whether it reaches along the run before the arc and the run after it.
    #[serde(default = "both", skip_serializing_if = "is_both")]
    pub sides: [bool; 2],
    /// The path's length over the part less the integral of its distance
    /// from the centre over the turn (mm).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub excess: f64,
    /// Where one of the runs it reaches along is a curve (mitcad#7118): the
    /// fractions of the run before the arc and of the one after it that it
    /// takes, `lead` and `sides` then saying nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken: Option<[f64; 2]>,
}

impl SweptSpread {
    /// How far the part reaches along the straight runs before and after the
    /// arc.
    pub fn leads(&self) -> [f64; 2] {
        self.sides.map(|on| if on { self.lead } else { 0.0 })
    }
}

impl SweptEmbedding {
    /// The flange moved by `t`, a rigid motion or a mirror; its chart stays.
    pub fn transformed(&self, t: &Transform) -> SweptEmbedding {
        SweptEmbedding {
            front_frame: t.apply_frame(&self.front_frame),
            ..self.clone()
        }
    }

    /// The width of the flange laid flat beside a straight run.
    pub fn width(&self) -> f64 {
        self.pieces.last().map_or(0.0, |p| p.to)
    }

    /// The flange's bends as the Flat Pattern numbers them: the section's
    /// arcs, then the runs that turn.
    pub fn arcs(&self) -> Vec<SweptArc> {
        let section = self
            .pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| p.centre.is_some())
            .map(|(i, _)| SweptArc::Section(i));
        let path = self
            .runs
            .iter()
            .enumerate()
            .filter(|(_, r)| r.turn != 0.0)
            .map(|(i, _)| SweptArc::Path(i));
        section.chain(path).collect()
    }
}

/// A bend of a Swept Flange: one along the flange (a piece of its section)
/// or one across it (a run of its path).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweptArc {
    Section(usize),
    Path(usize),
}
