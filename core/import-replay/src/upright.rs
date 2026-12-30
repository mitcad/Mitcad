// SPDX-License-Identifier: MIT
//! A design modelled with another up direction stood on Z up (mitcad#1937).
//!
//! MitCad models with Z up: its Front view looks along +Y with +Z up. A
//! design file says how it was modelled by its standard `FRONT` named view
//! (`document.named_views`, read by the `.f3d` decoder): a design modelled
//! with Y up has a Front view that looks along -Z with +Y up, so in
//! MitCad's views it lay on its side. After the replay the import turns
//! such a design by the quarter turns that take its Front view onto
//! MitCad's (Y up: 90 degrees about X), with the model's Reorient Design
//! ([`mitcad_model::Document::reorient_design`]): a rewrite of the
//! definitions, so the design stays parametric, its sketches stay on
//! their (turned) origin planes and its coordinates, exports and views
//! agree. The turn is part of the import's undo step.
//!
//! A Front view that is not along the model axes, or a design without
//! a Front view, is left as it is, and the report says that the file does
//! not tell which way is up in it (mitcad#2898: a Y-up design left so
//! would show its Top-plane sketches in MitCad's Front view without a
//! word). Where Reorient Design refuses the turn, or the import was
//! stopped before it, the design stays as modelled and the report says
//! why ([`UprightReport::error`], and a warning).
//!
//! A Z-up design whose Front the user set to look down on it keeps the
//! Front view of a Y-up design and is turned like one: the files keep no
//! other record of the up direction (mitcad#2959, the survey in
//! `core/import/docs/f3d.md`), and Reorient Design turns such a design
//! back.

use mitcad_dump::Dump;
use mitcad_model::reorient::{Turn, TurnAxis};
use mitcad_model::{Document, Kernel};
use serde::Serialize;

use crate::report::DesignReport;
use crate::{trace_clock, tracing};

/// How the import stood a design on Z up.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct UprightReport {
    /// The design's up direction as modelled (`+Y`), from its Front view;
    /// empty (and left out) where the file does not tell it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub up: String,
    /// The turn's rotation matrix (rows), in model coordinates.
    pub matrix: [[f64; 3]; 3],
    /// Whether the design was turned.
    pub turned: bool,
    /// Why it was not, in words (Reorient Design's refusal).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The design's Front view: the direction it looks along and its up
/// vector, each a signed model axis; `None` without a Front view or for one
/// that is not along the axes.
pub fn front_view(dump: &Dump) -> Option<([f64; 3], [f64; 3])> {
    let views = dump.document.as_ref()?.named_views.as_ref()?;
    let front = views.iter().find(|v| {
        v.name
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case("FRONT"))
    })?;
    let (eye, target, up) = (front.eye?, front.target?, front.up?);
    let sight = axis_of([target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]])?;
    let up = axis_of(up)?;
    (sight != up && sight.iter().zip(up).all(|(a, b)| a * b == 0.0)).then_some((sight, up))
}

/// The signed model axis a vector runs along (within 1e-6 of its length),
/// exactly.
fn axis_of(v: [f64; 3]) -> Option<[f64; 3]> {
    let length = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    if !length.is_finite() || length <= 0.0 {
        return None;
    }
    let mut axis = [0.0; 3];
    for (i, x) in v.iter().enumerate() {
        let x = x / length;
        if (x.abs() - 1.0).abs() <= 1e-6 {
            axis[i] = x.signum();
        } else if x.abs() > 1e-6 {
            return None;
        }
    }
    (axis.iter().filter(|x| **x != 0.0).count() == 1).then_some(axis)
}

/// MitCad's Front view: looking along +Y with +Z up.
const FRONT_SIGHT: [f64; 3] = [0.0, 1.0, 0.0];
const FRONT_UP: [f64; 3] = [0.0, 0.0, 1.0];

/// What the design's Front view tells of the way it was modelled
/// (mitcad#2898).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UpDirection {
    /// With Z up, as MitCad models: no turn.
    ZUp,
    /// With another up direction: the turn that takes its Front view onto
    /// MitCad's, and its up vector as modelled.
    Other(Turn, [f64; 3]),
    /// The file does not tell (in words why): the design is left as
    /// modelled.
    Unknown(&'static str),
}

/// Why the file does not tell the up direction: no Front view.
pub const NO_FRONT_VIEW: &str = "the file keeps no standard Front view";
/// Why the file does not tell the up direction: a Front view at an angle.
pub const FRONT_VIEW_OFF_AXES: &str = "its Front view is not along the model axes";

/// The design's up direction as its Front view tells it (see
/// [`UpDirection`]).
pub fn up_direction(dump: &Dump) -> UpDirection {
    let Some((sight, up)) = front_view(dump) else {
        return UpDirection::Unknown(if has_front_view(dump) {
            FRONT_VIEW_OFF_AXES
        } else {
            NO_FRONT_VIEW
        });
    };
    let quarters = |axis, n| Turn::about(axis, n);
    let turn = (0..4)
        .flat_map(|x| (0..4).flat_map(move |y| (0..4).map(move |z| (x, y, z))))
        .map(|(x, y, z)| {
            quarters(TurnAxis::Z, z)
                .after(&quarters(TurnAxis::Y, y).after(&quarters(TurnAxis::X, x)))
        })
        .find(|t| t.vector(sight) == FRONT_SIGHT && t.vector(up) == FRONT_UP);
    match turn {
        Some(turn) if turn.is_identity() => UpDirection::ZUp,
        Some(turn) => UpDirection::Other(turn, up),
        // (Two perpendicular model axes always have a turn: not reached.)
        None => UpDirection::Unknown(FRONT_VIEW_OFF_AXES),
    }
}

/// Whether the design keeps a named view `FRONT` with a whole camera,
/// whichever way it looks.
fn has_front_view(dump: &Dump) -> bool {
    dump.document
        .as_ref()
        .and_then(|d| d.named_views.as_ref())
        .is_some_and(|views| {
            views.iter().any(|v| {
                v.name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case("FRONT"))
                    && v.eye.is_some()
                    && v.target.is_some()
                    && v.up.is_some()
            })
        })
}

/// The name of a signed model axis (`+Y`).
fn axis_name(v: [f64; 3]) -> String {
    let i = v.iter().position(|x| *x != 0.0).unwrap_or(2);
    format!(
        "{}{}",
        if v[i] < 0.0 { "-" } else { "+" },
        ["X", "Y", "Z"][i]
    )
}

/// Turns a design modelled with another up direction to stand on Z up
/// (see the module documentation), writing what it did into the report.
pub fn stand_upright<K: Kernel>(doc: &mut Document<K>, dump: &Dump, report: &mut DesignReport) {
    let (turn, up) = match up_direction(dump) {
        UpDirection::ZUp => return,
        UpDirection::Unknown(why) => return report_unknown(why, report),
        UpDirection::Other(turn, up) => (turn, up),
    };
    let up = axis_name(up);
    let mut upright = UprightReport {
        up: up.clone(),
        matrix: turn.matrix(),
        ..UprightReport::default()
    };
    // (It builds the design once more, turned: seconds of the import that
    // the trace names, mitcad#7278.)
    trace!("the design, modelled with {up} up, is turned to stand on Z up");
    let turned = doc.reorient_design(turn);
    trace!("the design's turn ended");
    match turned {
        Ok(_) => upright.turned = true,
        Err(e) => {
            report.warnings.push(format!(
                "The design was modeled with {up} up and could not be turned to stand \
                 on Z up, so it lies as it was modeled: {e}"
            ));
            upright.error = Some(e.to_string());
        }
    }
    report.upright = Some(upright);
}

/// Why a design modelled with another up direction was not turned: the
/// import was stopped (mitcad#2898).
pub const STOPPED_BEFORE_TURN: &str = "the import was stopped before the design was turned";

/// A stopped import does not turn the design (the turn recomputes every
/// feature, which the stop is there to cut short): where the design needs
/// the turn, or the file does not tell, the report says that it lies as it
/// was modelled (mitcad#2898).
pub fn report_stopped(dump: &Dump, report: &mut DesignReport) {
    report_unturned(dump, report, STOPPED_BEFORE_TURN, |up| {
        format!(
            "The design was modeled with {up} up and the import was stopped before it was \
             turned to stand on Z up, so it lies as it was modeled; Reorient Design turns it"
        )
    });
}

/// Why a design modelled with another up direction was not turned: one of
/// the import's last steps did not return (mitcad#6827).
pub const GIVEN_UP_BEFORE_TURN: &str = "the import's last steps were given up before the turn";

/// The same for a design kept before its turn ([`crate::KeepDesign`]),
/// which is what the import gives when a step after that does not return
/// (mitcad#6827).
pub fn report_left_unturned(dump: &Dump, report: &mut DesignReport) {
    report_unturned(dump, report, GIVEN_UP_BEFORE_TURN, |up| {
        format!(
            "The design was modeled with {up} up and the import's last steps were given up \
             before it was turned to stand on Z up, so it lies as it was modeled; Reorient \
             Design turns it"
        )
    });
}

/// Whether the design needs the turn to stand on Z up.
pub fn to_turn(dump: &Dump) -> bool {
    matches!(up_direction(dump), UpDirection::Other(..))
}

/// The report of a design left as modelled, for `why`, with the `warning`
/// of its up direction where it needed the turn.
fn report_unturned(
    dump: &Dump,
    report: &mut DesignReport,
    why: &str,
    warning: impl FnOnce(&str) -> String,
) {
    let (turn, up) = match up_direction(dump) {
        UpDirection::ZUp => return,
        UpDirection::Unknown(why) => return report_unknown(why, report),
        UpDirection::Other(turn, up) => (turn, axis_name(up)),
    };
    report.warnings.push(warning(&up));
    report.upright = Some(UprightReport {
        up,
        matrix: turn.matrix(),
        turned: false,
        error: Some(why.to_owned()),
    });
}

/// The report of a design whose file does not tell which way is up in it
/// (`why`, in words): left as modelled, with a warning, so that a design
/// modelled with Y up does not lie on its side without a word.
fn report_unknown(why: &str, report: &mut DesignReport) {
    report.warnings.push(format!(
        "The file does not tell which way is up in the design ({why}), so it lies as it \
         was modeled; where its top shows in the Front view, Reorient Design turns it"
    ));
    report.upright = Some(UprightReport {
        up: String::new(),
        matrix: Turn::IDENTITY.matrix(),
        turned: false,
        error: Some(why.to_owned()),
    });
}
