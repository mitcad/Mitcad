// SPDX-License-Identifier: MIT
//! Thread undercuts (mitcad#3137): a groove at the end of an external
//! thread, before a shoulder, or a recess past a tapped hole's thread, so
//! that a die or a tap can cut the thread up to there. Its form and
//! dimensions come from the pitch's row of a table, each value editable:
//!
//! - External threads: ISO 4755:1983 "Fasteners - Thread undercuts for
//!   external metric ISO threads", one form, as reproduced word for word
//!   by the Indian Standard IS 1369 (Part 2):1993, which adopts it
//!   unchanged and is freely available from Public.Resource.Org
//!   (<https://law.resource.org/pub/in/bis/S01/is.1369.2.1993.pdf>, its
//!   Table). `width` is its g2 max (3 P, the groove's whole width from the
//!   shoulder to where its transition meets the thread's diameter),
//!   `diameter` its dg (d minus the row's amount), `radius` its r; g1 min
//!   (the bottom's clear width) is listed for a transition of 30 degrees.
//! - Internal threads (blind tapped holes): IS 1369 (Part 3):1995
//!   "Dimensions for screw thread run-outs and undercuts for internal
//!   threads (blind tapped holes)", Table 1, freely available from the
//!   same place (<https://law.resource.org/pub/in/bis/S01/is.1369.3.1995.pdf>);
//!   its foreword names DIN 76 Part 1 as its basis. Two forms: C, normal
//!   (the default, "when no indications to the contrary appear"), and D,
//!   short ("only when a short thread undercut is required for technical
//!   reasons"). `width` is g2 max (from the recess's far end to where its
//!   transition starts), `diameter` dg (d plus the row's amount), `radius`
//!   r.
//!
//! Both standards draw the transition on the thread's side at 30 degrees
//! (minimum) to the axis and round the groove's corner at its far end by r.
//! ISO 4755 has no short form for external threads (IS 1369-2's foreword:
//! the short form was deleted).

use serde::{Deserialize, Serialize};

use super::{ThreadChamferEnds, ThreadScale};
use crate::features::EvalContext;
use crate::features::thread_table::{ThreadData, ThreadStandard};
use crate::kernel::Kernel;
use crate::parameters::ParamId;

/// The form of an undercut (IS 1369-3's C and D): `normal` (the
/// default) or `short`, only for a tapped hole.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UndercutForm {
    #[default]
    Normal,
    Short,
}

impl UndercutForm {
    pub fn is_normal(&self) -> bool {
        *self == Self::Normal
    }
}

/// The default angle of an undercut's transition to the axis: 30 degrees,
/// both tables' (the minimum their g1 is based on).
pub const DEFAULT_UNDERCUT_ANGLE: f64 = std::f64::consts::FRAC_PI_6;

/// A thread undercut (mitcad#3137) at ends of each face's thread part:
/// where the part ends inside the face, a groove past that end, `width`
/// long; where it reaches the face's end (a shoulder, a hole's bottom),
/// the groove takes the last `width` of the face, the thread running into
/// it. Each value left out follows the table's row for the thread's pitch
/// (and changes with the size); a value given is kept. `ends` are measured
/// as a fade's ([`super::ThreadFade`]): the start is the end `location`
/// names, the end the other one, `end` without; a tapped hole's from the
/// hole's start, so that its `end` is the thread's deep end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadUndercut<P = ParamId> {
    #[serde(default, skip_serializing_if = "UndercutForm::is_normal")]
    pub form: UndercutForm,
    /// The groove's whole width along the axis (g2).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub width: Option<P>,
    /// The bottom's diameter (dg).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub diameter: Option<P>,
    /// The radius of the bottom's corner at the far end (r).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    /// The transition's angle to the axis; [`DEFAULT_UNDERCUT_ANGLE`]
    /// without.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    #[serde(default = "undercut_end", skip_serializing_if = "is_undercut_end")]
    pub ends: ThreadChamferEnds,
    /// How a modelled thread's grooves meet the groove (mitcad#5242,
    /// [`UndercutGrooves`]). A stored modelled thread's undercut always
    /// has it, except in design files written before it existed, which are
    /// read as `flat`; a command without it means `run_in`
    /// ([`super::ThreadDef::settle_ends`]). Ignored on a cosmetic thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grooves: Option<UndercutGrooves>,
}

/// How a modelled thread's grooves meet its undercut (mitcad#5242).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UndercutGrooves {
    /// The undercut decides where they end: past the thread's end inside
    /// the face they run on into the groove's transition, a tenth of a
    /// pitch past where it reaches the thread's root, so that no flat wall
    /// is left before the groove; where the thread reaches the face's end
    /// they stop before the groove's corner. Never into the corner's
    /// radius, the shoulder or the hole's floor.
    RunIn,
    /// As they were cut before: stopped flat at the thread's end inside the
    /// face, run on through the groove where the thread reaches the face's
    /// end. Undercuts of designs saved before.
    Flat,
}

impl UndercutGrooves {
    /// How the grooves of a modelled thread settled with `ends`
    /// ([`super::ThreadDef::settle_ends`]) meet its undercut: `run_in` for
    /// a command's `run_out`, `flat` for a design file's `flat`.
    pub(crate) fn settled(ends: super::ThreadEnds) -> Self {
        match ends {
            super::ThreadEnds::RunOut => Self::RunIn,
            super::ThreadEnds::Flat => Self::Flat,
        }
    }
}

impl<P> ThreadUndercut<P> {
    /// Gives an undercut without `grooves` `grooves`: `run_in` for a
    /// command (a thread made or edited from now on), `flat` for a design
    /// file written before mitcad#5242, whose grooves were cut so.
    pub(crate) fn settle_grooves(&mut self, grooves: UndercutGrooves) {
        if self.grooves.is_none() {
            self.grooves = Some(grooves);
        }
    }

    /// Whether a modelled thread's grooves stop at the undercut as before
    /// mitcad#5242 ([`UndercutGrooves::Flat`]).
    pub fn flat_grooves(&self) -> bool {
        self.grooves == Some(UndercutGrooves::Flat)
    }
}

fn undercut_end() -> ThreadChamferEnds {
    ThreadChamferEnds::End
}

fn is_undercut_end(ends: &ThreadChamferEnds) -> bool {
    *ends == ThreadChamferEnds::End
}

impl<P> ThreadUndercut<P> {
    /// The undercut with its values mapped, under `<prefix>width` and the
    /// others.
    pub fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<ThreadUndercut<Q>, E> {
        let mut value = |name: &str, v: &Option<P>| {
            v.as_ref()
                .map(|v| f(&format!("{prefix}{name}"), v))
                .transpose()
        };
        Ok(ThreadUndercut {
            form: self.form,
            width: value("width", &self.width)?,
            diameter: value("diameter", &self.diameter)?,
            radius: value("radius", &self.radius)?,
            angle: value("angle", &self.angle)?,
            ends: self.ends,
            grooves: self.grooves,
        })
    }
}

/// A row of an undercut table (mm): the pitch, how much the bottom's
/// diameter lies below an external thread's nominal diameter or above an
/// internal one's, the bottom's clear width (g1 min), the whole width (g2
/// max) and the corner's radius (r).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UndercutRow {
    pub pitch: f64,
    pub diameter_offset: f64,
    pub clear_width: f64,
    pub width: f64,
    pub radius: f64,
}

/// ISO 4755:1983's table (IS 1369 Part 2:1993, Table): P, d - dg, g1 min,
/// g2 max, r. Every g2 is 3 P as its heading says, but P 5.5's, which is
/// printed 17.5 (not 16.5) and kept as printed.
const EXTERNAL: [[f64; 5]; 23] = [
    [0.25, 0.4, 0.4, 0.75, 0.12],
    [0.3, 0.5, 0.5, 0.9, 0.16],
    [0.35, 0.6, 0.6, 1.05, 0.16],
    [0.4, 0.7, 0.6, 1.2, 0.2],
    [0.45, 0.7, 0.7, 1.35, 0.2],
    [0.5, 0.8, 0.8, 1.5, 0.2],
    [0.6, 1.0, 0.9, 1.8, 0.4],
    [0.7, 1.1, 1.1, 2.1, 0.4],
    [0.75, 1.2, 1.2, 2.25, 0.4],
    [0.8, 1.3, 1.3, 2.4, 0.4],
    [1.0, 1.6, 1.6, 3.0, 0.6],
    [1.25, 2.0, 2.0, 3.75, 0.6],
    [1.5, 2.3, 2.5, 4.5, 0.8],
    [1.75, 2.6, 3.0, 5.25, 1.0],
    [2.0, 3.0, 3.4, 6.0, 1.0],
    [2.5, 3.6, 4.4, 7.5, 1.2],
    [3.0, 4.4, 5.2, 9.0, 1.6],
    [3.5, 5.0, 6.2, 10.5, 1.6],
    [4.0, 5.7, 7.0, 12.0, 2.0],
    [4.5, 6.4, 8.0, 13.5, 2.5],
    [5.0, 7.0, 9.0, 15.0, 2.5],
    [5.5, 7.7, 11.0, 17.5, 3.2],
    [6.0, 8.3, 11.0, 18.0, 3.2],
];

/// IS 1369 Part 3:1995's Table 1, the undercut's columns: P, dg - d, g1
/// min of forms C and D, g2 max of forms C and D, r.
const INTERNAL: [[f64; 7]; 24] = [
    [0.2, 0.1, 0.8, 0.5, 1.2, 0.9, 0.1],
    [0.25, 0.1, 1.0, 0.6, 1.4, 1.0, 0.12],
    [0.3, 0.1, 1.2, 0.75, 1.6, 1.25, 0.16],
    [0.35, 0.2, 1.4, 0.9, 1.9, 1.4, 0.16],
    [0.4, 0.2, 1.6, 1.0, 2.2, 1.6, 0.2],
    [0.45, 0.2, 1.8, 1.1, 2.4, 1.7, 0.2],
    [0.5, 0.3, 2.0, 1.25, 2.7, 2.0, 0.2],
    [0.6, 0.3, 2.4, 1.5, 3.3, 2.4, 0.4],
    [0.7, 0.3, 2.8, 1.75, 3.8, 2.75, 0.4],
    [0.75, 0.3, 3.0, 1.9, 4.0, 2.9, 0.4],
    [0.8, 0.3, 3.2, 2.0, 4.2, 3.0, 0.4],
    [1.0, 0.5, 4.0, 2.5, 5.2, 3.7, 0.6],
    [1.25, 0.5, 5.0, 3.2, 6.7, 4.9, 0.6],
    [1.5, 0.5, 6.0, 3.8, 7.8, 5.6, 0.8],
    [1.75, 0.5, 7.0, 4.3, 9.1, 6.4, 1.0],
    [2.0, 0.5, 8.0, 5.0, 10.3, 7.3, 1.0],
    [2.5, 0.5, 10.0, 6.3, 13.0, 9.3, 1.2],
    [3.0, 0.5, 12.0, 7.5, 15.2, 10.7, 1.6],
    [3.5, 0.5, 14.0, 9.0, 17.7, 12.7, 1.6],
    [4.0, 0.5, 16.0, 10.0, 20.0, 14.0, 2.0],
    [4.5, 0.5, 18.0, 11.0, 23.0, 16.0, 2.0],
    [5.0, 0.5, 20.0, 12.5, 26.0, 18.5, 2.5],
    [5.5, 0.5, 22.0, 14.0, 28.0, 20.0, 3.2],
    [6.0, 0.5, 24.0, 15.0, 30.0, 21.0, 3.2],
];

/// The table's row for a pitch (within a micrometre): ISO 4755's for an
/// external thread (its one form, `normal`), IS 1369-3's form C (`normal`)
/// or D (`short`) for an internal one; none for a pitch the table does not
/// list or a short external undercut.
pub fn undercut_row(pitch: f64, internal: bool, form: UndercutForm) -> Option<UndercutRow> {
    const NEAR: f64 = 1e-6;
    if internal {
        INTERNAL
            .iter()
            .find(|row| (row[0] - pitch).abs() <= NEAR)
            .map(|row| {
                let short = form == UndercutForm::Short;
                UndercutRow {
                    pitch: row[0],
                    diameter_offset: row[1],
                    clear_width: if short { row[3] } else { row[2] },
                    width: if short { row[5] } else { row[4] },
                    radius: row[6],
                }
            })
    } else if form == UndercutForm::Normal {
        EXTERNAL
            .iter()
            .find(|row| (row[0] - pitch).abs() <= NEAR)
            .map(|row| UndercutRow {
                pitch: row[0],
                diameter_offset: row[1],
                clear_width: row[2],
                width: row[3],
                radius: row[4],
            })
    } else {
        None
    }
}

/// An undercut's dimensions (mm, the angle in radians to the axis).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UndercutSize {
    pub width: f64,
    pub diameter: f64,
    pub radius: f64,
    pub angle: f64,
}

/// The table's dimensions of an undercut on a thread of `data` (its
/// nominal diameter and pitch), on an internal or an external face.
pub fn table_size(data: &ThreadData, internal: bool, form: UndercutForm) -> Option<UndercutSize> {
    let row = undercut_row(data.pitch, internal, form)?;
    Some(UndercutSize {
        width: row.width,
        diameter: if internal {
            data.major + row.diameter_offset
        } else {
            data.major - row.diameter_offset
        },
        radius: row.radius,
        angle: DEFAULT_UNDERCUT_ANGLE,
    })
}

/// Checks an undercut's thread: a straight metric thread (ISO metric or a
/// custom thread of the 60-degree profile), not tapered.
pub(crate) fn check_undercut_thread(standard: ThreadStandard, tapers: bool) -> Result<(), String> {
    if tapers {
        return Err("a tapered taper pipe thread has no undercut".to_owned());
    }
    if !matches!(standard, ThreadStandard::IsoMetric | ThreadStandard::Custom) {
        return Err("the undercut tables are for metric threads".to_owned());
    }
    Ok(())
}

/// Checks an undercut's values: a width and a diameter greater than zero,
/// a radius of 0 or more and a transition angle between 0 and 90 degrees
/// to the axis.
pub(crate) fn check_undercut_size(size: &UndercutSize) -> Result<(), String> {
    if !(size.width.is_finite() && size.width > 0.0) {
        return Err(format!(
            "the undercut's width must be greater than zero, got {}",
            size.width
        ));
    }
    if !(size.diameter.is_finite() && size.diameter > 0.0) {
        return Err(format!(
            "the undercut's diameter must be greater than zero, got {}",
            size.diameter
        ));
    }
    if !(size.radius.is_finite() && size.radius >= 0.0) {
        return Err(format!(
            "the undercut's radius must not be negative, got {}",
            size.radius
        ));
    }
    if !(size.angle > 0.0 && size.angle < std::f64::consts::FRAC_PI_2) {
        return Err(format!(
            "the undercut's transition angle must be between 0 and 90 degrees to the axis, got {}°",
            size.angle.to_degrees()
        ));
    }
    Ok(())
}

impl ThreadUndercut {
    /// The undercut's dimensions on a thread of `data` on an internal or
    /// an external face: each value given, or the table's row for the
    /// pitch; checked.
    pub(crate) fn size_of<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        data: &ThreadData,
        internal: bool,
    ) -> Result<UndercutSize, String> {
        self.scaled_size_of(ctx, data, internal, ThreadScale::NONE)
    }

    /// [`ThreadUndercut::size_of`] on a copy scaled by `scale`, whose thread
    /// is of `data` (mitcad#6741): the diameter given is scaled with the
    /// copy's diameters and the width given along its axis; the radius given
    /// with the smaller of the two, so that it keeps its room.
    pub(crate) fn scaled_size_of<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        data: &ThreadData,
        internal: bool,
        scale: ThreadScale,
    ) -> Result<UndercutSize, String> {
        if !internal && self.form == UndercutForm::Short {
            return Err(
                "the short undercut is for tapped holes: an external thread's undercut has one \
                 form"
                    .to_owned(),
            );
        }
        let table = table_size(data, internal, self.form);
        let mut value = |id: Option<ParamId>, row: Option<f64>, by: f64| -> Result<f64, String> {
            match (id, row) {
                (Some(id), _) => Ok(ctx.param(id)? * by),
                (None, Some(row)) => Ok(row),
                (None, None) => Err(
                    "the undercut table has no row for this thread's pitch: give the undercut's \
                     width, diameter and radius"
                        .to_owned(),
                ),
            }
        };
        let size = UndercutSize {
            width: value(self.width, table.map(|t| t.width), scale.along)?,
            diameter: value(self.diameter, table.map(|t| t.diameter), scale.diameters)?,
            radius: value(
                self.radius,
                table.map(|t| t.radius),
                scale.along.min(scale.diameters),
            )?,
            angle: value(self.angle, Some(DEFAULT_UNDERCUT_ANGLE), 1.0)?,
        };
        check_undercut_size(&size)?;
        Ok(size)
    }
}

/// Checks that undercuts of `width` at the asked ends (low, high) of a
/// thread's part from `from` to `to` along a face of `length` fit
/// (mitcad#3137), as the kernel places them: past an end inside the face
/// the face must go on at least the width; where the part reaches the
/// face's end the thread must be longer than the width (and longer than
/// both where both ends have one). `wall`: a hole's wall rather than a
/// face.
pub(crate) fn check_undercut_room(
    (low, high): (bool, bool),
    (from, to): (f64, f64),
    length: f64,
    width: f64,
    wall: bool,
) -> Result<(), String> {
    const NEAR: f64 = 1e-6;
    let past = |room: f64| -> Result<(), String> {
        if width > room + NEAR {
            Err(if wall {
                "the thread's undercut runs past the end of the wall: narrow the undercut or \
                 shorten the thread"
            } else {
                "the thread's undercut runs past the end of the face: narrow the undercut or \
                 shorten the thread"
            }
            .to_owned())
        } else {
            Ok(())
        }
    };
    // How much of the thread's part each end's groove takes.
    let mut taken = 0.0;
    if low {
        if from > NEAR {
            past(from)?;
        } else {
            taken += width;
        }
    }
    if high {
        if length - to > NEAR {
            past(length - to)?;
        } else {
            taken += width;
        }
    }
    if taken > 0.0 && taken >= to - from - NEAR {
        return Err(
            "the thread's undercut is wider than the thread is long: lengthen the thread or \
             narrow the undercut"
                .to_owned(),
        );
    }
    Ok(())
}

/// Whether a fade and an undercut ask for the same end of a thread.
pub(crate) fn ends_meet(a: ThreadChamferEnds, b: ThreadChamferEnds) -> bool {
    let (a_low, a_high) = a.low_high(super::ThreadEnd::LowEnd);
    let (b_low, b_high) = b.low_high(super::ThreadEnd::LowEnd);
    (a_low && b_low) || (a_high && b_high)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metric(designation: &str) -> ThreadData {
        crate::features::thread_table::lookup(ThreadStandard::IsoMetric, designation).unwrap()
    }

    #[test]
    fn an_m6_external_threads_undercut_is_the_pitch_1_row() {
        let size = table_size(&metric("M6x1"), false, UndercutForm::Normal).unwrap();
        assert!((size.width - 3.0).abs() < 1e-9);
        assert!((size.diameter - 4.4).abs() < 1e-9);
        assert!((size.radius - 0.6).abs() < 1e-9);
        assert!((size.angle.to_degrees() - 30.0).abs() < 1e-9);
        // ISO 4755 has no short form.
        assert!(table_size(&metric("M6x1"), false, UndercutForm::Short).is_none());
    }

    #[test]
    fn an_m10_holes_recess_is_the_pitch_1_5_row_of_form_c_or_d() {
        let normal = table_size(&metric("M10x1.5"), true, UndercutForm::Normal).unwrap();
        assert!((normal.width - 7.8).abs() < 1e-9);
        assert!((normal.diameter - 10.5).abs() < 1e-9);
        assert!((normal.radius - 0.8).abs() < 1e-9);
        let short = table_size(&metric("M10x1.5"), true, UndercutForm::Short).unwrap();
        assert!((short.width - 5.6).abs() < 1e-9);
        assert!((short.diameter - 10.5).abs() < 1e-9);
        // A fine thread takes its pitch's row: M10x1.25 the 1.25 one.
        let fine = table_size(&metric("M10x1.25"), false, UndercutForm::Normal).unwrap();
        assert!((fine.width - 3.75).abs() < 1e-9);
        assert!((fine.diameter - 8.0).abs() < 1e-9);
    }

    #[test]
    fn the_tables_rows_hold_together() {
        // Each row's g2 max is 3 P (the column's heading, "= 3P"), but for
        // P 5.5, which the source prints as 17.5 and which is kept as
        // printed; the clear width is at least the whole width less the
        // transition at 30 degrees from the thread's diameter to the
        // bottom (its footnote), within the table's rounding.
        for row in EXTERNAL {
            let [pitch, offset, clear, width, _] = row;
            let printed = if (pitch - 5.5).abs() < 1e-9 {
                17.5
            } else {
                3.0 * pitch
            };
            assert!((width - printed).abs() < 1e-9, "{row:?}");
            let transition = offset / 2.0 / DEFAULT_UNDERCUT_ANGLE.tan();
            assert!(clear >= width - transition - 0.2 * pitch, "{row:?}");
        }
        for row in INTERNAL {
            // Form D narrower than C, the pitches growing.
            assert!(row[3] < row[2] && row[5] < row[4], "{row:?}");
        }
        assert!(EXTERNAL.windows(2).all(|w| w[0][0] < w[1][0]));
        assert!(INTERNAL.windows(2).all(|w| w[0][0] < w[1][0]));
    }

    #[test]
    fn an_undercut_must_fit_its_face() {
        // Past an end inside the face: room for the width.
        assert!(check_undercut_room((false, true), (0.0, 12.0), 15.0, 3.0, false).is_ok());
        let error = check_undercut_room((false, true), (0.0, 13.0), 15.0, 3.0, false).unwrap_err();
        assert!(error.contains("runs past the end of the face"), "{error}");
        // At the face's end: the thread longer than the groove.
        assert!(check_undercut_room((false, true), (0.0, 15.0), 15.0, 3.0, false).is_ok());
        let error = check_undercut_room((true, true), (0.0, 5.0), 5.0, 3.0, true).unwrap_err();
        assert!(error.contains("wider than the thread is long"), "{error}");
        assert!(ends_meet(ThreadChamferEnds::End, ThreadChamferEnds::Both));
        assert!(!ends_meet(ThreadChamferEnds::End, ThreadChamferEnds::Start));
    }
}
