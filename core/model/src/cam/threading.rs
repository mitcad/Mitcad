// SPDX-License-Identifier: MIT
//! Turn Threading from a standard thread (mitcad#2782, GitHub
//! mitcad/Mitcad#852): the numbers a lathe programmer fills in from a
//! thread's designation (`M20x1.5`, `1/2-13 UNC`, `G 1/2`, `1/2-14 NPT`,
//! `R 1/2`, `Tr16x4`), from the thread table
//! ([`crate::features::thread_table`]) and each form's rule for how deep
//! it is cut:
//!
//! - **The crest diameter X1 at the start**: the major diameter outside,
//!   the bore (the basic minor diameter; `d - P` for a trapezoidal nut)
//!   inside. A taper pipe thread's at its start: the free, small end
//!   outside, the opening inside.
//! - **X2 at the end**: X1 for a straight thread; a taper pipe thread's
//!   cone, 1:16 on the diameter, growing into the part outside and
//!   shrinking inside. The panel and the generation work it out from the
//!   X1 and the Z span in use ([`ThreadCut::end_diameter`]), so a face's or
//!   an edited X1 keeps the taper; the table's own X1 and standard length
//!   give it when nothing else is known.
//! - **The depth (radius)** for a full-profile insert: 0.6134 P outside
//!   and 0.5413 P inside on the 60-degree profile (metric, unified, tyre
//!   valve, forming screw; the depths Threading always took from the
//!   pitch), 2H/3 (0.6403 P) on the 55-degree Whitworth profile (BSW, BSF,
//!   G, R, Rc), 0.8 P on NPT's flat one, and ISO 2904's flank height
//!   0.5 P plus the crest clearance on a trapezoidal thread.
//! - **A partial-profile insert** with a tip radius `r` sits back from its
//!   own sharp apex by `r k`, `k = 1 / sin(angle / 2) - 1`, and that apex
//!   must land where the full profile's would for the flanks (and so the
//!   pitch diameter) to come out right: it goes deeper by `(r_std - r) k`,
//!   `r_std` the full profile's root radius (H/6 outside and H/8 inside on
//!   the 60-degree profile, the Whitworth root, NPT's 0.033 P truncation).
//!   A trapezoidal thread has a flat root and no such correction.
//!
//! Tolerance classes are not applied: cut one, gauge it and trim on the
//! wear offset.

use super::engine::turning::ops::{external_thread_height, internal_thread_height};
use crate::features::thread_table::{self, ThreadData, ThreadStandard};

/// A thread's profile, for its depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// ISO 68-1's 60-degree profile: metric, unified, tyre valve, forming.
    Iso,
    /// The 55-degree Whitworth profile: BSW, BSF, G, R and Rc.
    Whitworth,
    /// NPT's 60-degree profile, truncated flat.
    Npt,
    /// ISO 2904's 30-degree trapezoidal profile.
    Trapezoidal,
}

impl Form {
    /// The form of a standard's threads; a thread of a size of its own is
    /// not in the table and is refused in words.
    pub fn of(standard: ThreadStandard) -> Result<Self, String> {
        Ok(match standard {
            ThreadStandard::Whitworth | ThreadStandard::IsoTaper => Form::Whitworth,
            ThreadStandard::Npt => Form::Npt,
            ThreadStandard::Trapezoidal => Form::Trapezoidal,
            ThreadStandard::IsoMetric
            | ThreadStandard::Unified
            | ThreadStandard::TyreValve
            | ThreadStandard::FormingScrew => Form::Iso,
            ThreadStandard::Custom => {
                return Err("A thread of a size of its own is not in the thread table: \
                     leave the standard out and type the thread's values."
                    .to_owned());
            }
        })
    }

    /// The form's name as the api gives it.
    pub fn id(self) -> &'static str {
        match self {
            Form::Iso => "iso",
            Form::Whitworth => "whitworth",
            Form::Npt => "npt",
            Form::Trapezoidal => "trapezoidal",
        }
    }

    /// The included angle of its profile, degrees.
    pub fn angle(self) -> f64 {
        match self {
            Form::Iso | Form::Npt => 60.0,
            Form::Whitworth => 55.0,
            Form::Trapezoidal => 30.0,
        }
    }

    /// The height of the sharp V, a multiple of the pitch.
    fn sharp(self) -> f64 {
        1.0 / (2.0 * (self.angle() / 2.0).to_radians().tan())
    }

    /// How far a tip radius sits back from the V's apex, per mm of radius
    /// (1 at 60 degrees, 1.166 at 55).
    fn setback(self) -> f64 {
        1.0 / (self.angle() / 2.0).to_radians().sin() - 1.0
    }

    /// The radial depth cut by a full-profile insert.
    pub fn depth(self, pitch: f64, inside: bool) -> f64 {
        match self {
            // The depths Threading takes from the pitch without a
            // standard, so a typed thread and a chosen one agree.
            Form::Iso if inside => internal_thread_height(pitch),
            Form::Iso => external_thread_height(pitch),
            Form::Whitworth => 2.0 / 3.0 * self.sharp() * pitch,
            Form::Npt => 0.8 * pitch,
            Form::Trapezoidal => 0.5 * pitch + thread_table::trapezoidal_crest_clearance(pitch),
        }
    }

    /// How much deeper (negative: shallower) a partial-profile insert of
    /// tip radius `tip` cuts than a full-profile one; none for a
    /// trapezoidal thread, whose root is flat.
    pub fn tip_correction(self, pitch: f64, inside: bool, tip: f64) -> Option<f64> {
        let k = self.setback();
        let root = match self {
            Form::Iso if inside => self.sharp() * pitch / 8.0,
            Form::Iso => self.sharp() * pitch / 6.0,
            // BS 84: H/6 off the apex.
            Form::Whitworth => self.sharp() * pitch / (6.0 * k),
            // NPT's 0.033 P flat as the setback of a radius.
            Form::Npt => 0.033 * pitch / k,
            Form::Trapezoidal => return None,
        };
        Some((root - tip) * k)
    }
}

/// The depth (radius) Threading cuts when none is given: the form's of the
/// standard thread chosen at the pitch in use, with a partial-profile
/// insert's correction for its tip radius (`tip`); without a standard, the
/// depth from the pitch on the 60-degree rule (0.6134 P outside, 0.5413 P
/// inside), whatever the tool, as Threading always took it. A
/// partial-profile insert whose angle is not the form's, or on a
/// trapezoidal thread, is refused in words: its correction is not known.
pub fn auto_depth(
    form: Option<Form>,
    pitch: f64,
    inside: bool,
    tool_angle: f64,
    tip: Option<f64>,
) -> Result<f64, String> {
    let Some(form) = form else {
        return Ok(if inside {
            internal_thread_height(pitch)
        } else {
            external_thread_height(pitch)
        });
    };
    let full = form.depth(pitch, inside);
    let Some(tip) = tip else {
        return Ok(full);
    };
    if (tool_angle - form.angle()).abs() > 0.5 {
        return Err(
            "The partial-profile insert's angle is not the thread's: give the thread's depth."
                .to_owned(),
        );
    }
    match form.tip_correction(pitch, inside, tip) {
        Some(correction) => Ok(full + correction),
        None => Err(
            "A partial-profile insert's depth is not known for a trapezoidal \
             thread: give the thread's depth."
                .to_owned(),
        ),
    }
}

/// A standard thread's numbers for Turn Threading.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadCut {
    /// The canonical designation.
    pub designation: String,
    pub form: Form,
    pub pitch: f64,
    /// The crest diameter at the start (X1) and at the end (X2, over
    /// `length`).
    pub diameter: f64,
    pub diameter_end: f64,
    /// The length X2 is worked out over: the one given, a taper pipe
    /// thread's standard length when none is; none for a straight thread
    /// given none.
    pub length: Option<f64>,
    /// How much the diameter changes per mm along the axis: 1/16 on a
    /// taper pipe thread, 0 on a straight one.
    pub taper: f64,
    /// The radial depth for a full-profile insert.
    pub depth: f64,
}

impl ThreadCut {
    /// A standard thread's numbers on the outside or in a bore, its taper
    /// over `length` (its standard length when none). Multi-start threads
    /// are refused.
    pub fn of(data: &ThreadData, inside: bool, length: Option<f64>) -> Result<Self, String> {
        if data.starts > 1 {
            return Err(
                "The thread has more than one start: Threading cuts single-start threads."
                    .to_owned(),
            );
        }
        let form = Form::of(data.standard)?;
        let pitch = data.pitch;
        let depth = form.depth(pitch, inside);
        let (diameter, length) = match data.taper_start(inside) {
            Some((major, minor, _)) => (
                if inside { minor } else { major },
                length.or(data.taper.map(|t| t.length)),
            ),
            None if !inside => (data.major, length),
            None if form == Form::Trapezoidal => (data.major - pitch, length),
            None => (data.minor, length),
        };
        let taper = data.taper.map_or(0.0, |t| t.per_length);
        let mut cut = ThreadCut {
            designation: data.designation.clone(),
            form,
            pitch,
            diameter,
            diameter_end: diameter,
            length,
            taper,
            depth,
        };
        if let Some(l) = length {
            cut.diameter_end = cut.end_diameter(diameter, l, inside);
        }
        Ok(cut)
    }

    /// The numbers of the thread `designation` of `standard`; a size the
    /// table does not have is refused in words.
    pub fn lookup(
        standard: ThreadStandard,
        designation: &str,
        inside: bool,
        length: Option<f64>,
    ) -> Result<Self, String> {
        Form::of(standard)?;
        let data = thread_table::lookup(standard, designation)
            .map_err(|_| "The thread's size is not in the thread table.".to_owned())?;
        Self::of(&data, inside, length)
    }

    /// The crest diameter at the end of a thread whose crest is `x1` at its
    /// start and which runs `span` along the axis: `x1` on a straight
    /// thread; on a taper pipe thread 1:16 larger outside (towards the
    /// chuck the pipe grows) and smaller inside (the bore narrows into the
    /// part).
    pub fn end_diameter(&self, x1: f64, span: f64, inside: bool) -> f64 {
        let change = span.abs() * self.taper;
        if inside { x1 - change } else { x1 + change }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn the_depths_of_each_form() {
        assert!(near(Form::Iso.depth(1.5, false), 0.9201));
        assert!(near(Form::Iso.depth(1.5, true), 0.8120));
        assert!(near(Form::Whitworth.depth(1.814, false), 1.1616));
        assert!(near(Form::Npt.depth(1.814, false), 1.4512));
        // Tr16x4: 0.5 P + 0.25.
        assert!(near(Form::Trapezoidal.depth(4.0, false), 2.25));
        // Without a standard: the pitch's 60-degree rule whatever the tool,
        // a 55-degree one too, as before.
        assert_eq!(auto_depth(None, 2.0, false, 55.0, None), Ok(0.6134 * 2.0));
        assert_eq!(
            auto_depth(None, 2.0, true, 60.0, Some(0.1)),
            Ok(0.5413 * 2.0)
        );
    }

    #[test]
    fn a_partial_profile_insert_goes_deeper_or_shallower() {
        // 60 degrees, P 2 outside: root H/6 = 0.2887, k = 1.
        assert!(near(
            Form::Iso.tip_correction(2.0, false, 0.05).unwrap(),
            0.2387
        ));
        // A blunter tip than full form on a fine pitch: shallower.
        assert!(Form::Iso.tip_correction(1.0, false, 0.2).unwrap() < 0.0);
        // A full-profile tip changes nothing.
        let root = Form::Iso.sharp() * 1.5 / 6.0;
        assert!(near(
            Form::Iso.tip_correction(1.5, false, root).unwrap(),
            0.0
        ));
        assert_eq!(Form::Trapezoidal.tip_correction(4.0, false, 0.1), None);
        // Refused in words where the correction is not known.
        assert!(
            auto_depth(Some(Form::Trapezoidal), 4.0, false, 30.0, Some(0.1))
                .unwrap_err()
                .contains("trapezoidal")
        );
        assert!(
            auto_depth(Some(Form::Whitworth), 1.814, false, 60.0, Some(0.1))
                .unwrap_err()
                .contains("angle")
        );
        // A full-profile insert takes the form's depth.
        assert_eq!(
            auto_depth(Some(Form::Npt), 1.814, false, 60.0, None),
            Ok(Form::Npt.depth(1.814, false))
        );
    }

    #[test]
    fn standard_threads_fill_x1_x2_and_the_depth() {
        let m20 = ThreadCut::lookup(ThreadStandard::IsoMetric, "M20x1.5", false, None).unwrap();
        assert!(
            near(m20.diameter, 20.0) && near(m20.diameter_end, 20.0),
            "{m20:?}"
        );
        assert!(near(m20.depth, 0.9201) && near(m20.pitch, 1.5));
        assert_eq!(m20.taper, 0.0);
        // The nut: bored to the basic minor diameter.
        let nut = ThreadCut::lookup(ThreadStandard::IsoMetric, "M20x1.5", true, None).unwrap();
        assert!(near(nut.diameter, 20.0 - 1.0825 * 1.5), "{nut:?}");
        // A taper pipe thread: the cone over its standard length, 1:16.
        let npt = ThreadCut::lookup(ThreadStandard::Npt, "1/2-14 NPT", false, None).unwrap();
        let l = npt.length.unwrap();
        assert!(l > 10.0, "{npt:?}");
        assert!(near(npt.diameter_end - npt.diameter, l / 16.0), "{npt:?}");
        // From another X1 over another span the taper stays 1:16.
        assert!(near(
            npt.end_diameter(36.657, 60.467, false),
            36.657 + 60.467 / 16.0
        ));
        // Inside it shrinks into the part; over a length given.
        let rc = ThreadCut::lookup(ThreadStandard::IsoTaper, "Rc 1/2", true, Some(16.0)).unwrap();
        assert!(near(rc.diameter - rc.diameter_end, 1.0), "{rc:?}");
        assert_eq!(rc.form, Form::Whitworth);
        // Refused in words: a size not in the table, a multi-start
        // thread, a thread of a size of its own.
        assert_eq!(
            ThreadCut::lookup(ThreadStandard::IsoMetric, "M21x7", false, None).unwrap_err(),
            "The thread's size is not in the thread table."
        );
        assert!(
            ThreadCut::lookup(ThreadStandard::Trapezoidal, "Tr10x4(P2)", false, None)
                .unwrap_err()
                .contains("more than one start")
        );
        assert!(
            ThreadCut::lookup(ThreadStandard::Custom, "M20x1.5", false, None)
                .unwrap_err()
                .contains("size of its own")
        );
    }
}
