// SPDX-License-Identifier: MIT
//! Knurl (mitcad#4614; reference/sweeps-surfaces.md "Knurls"): a modelled knurled surface on
//! the outside of cylindrical faces, in the forms of DIN 82 and ISO 13444:
//! straight (RAA), diagonal left or right (RBL, RBR) and crossed with raised
//! or sunken points (RGE, RGV); the diagonal and crossed grooves at 30
//! degrees to the axis.
//!
//! The pitch (the standard's series 0.5, 0.6, 0.8, 1.0, 1.2 and 1.6 mm, or
//! any other) is measured across the grooves on the face. The grooves round
//! the face are rounded to a whole number, so that the teeth close round it
//! ([`knurl_size`]); the panel says how many and the pitch that gives. The
//! tooth angle is 90 degrees: developed onto the face, each groove is a V
//! with a sharp root, 0.45 of the pitch deep, and each tooth keeps a flat
//! on the face's own cylinder a tenth of the pitch wide.
//!
//! The knurl covers the face's length, or `length` from `offset` measured
//! from `location` (as a thread's part). The kernel builds each band at once
//! ([`crate::kernel::Kernel::knurl`]); the bodies keep their ids, the
//! knurl's faces are named `<feature>:knurl(<face>)#k`.

use std::f64::consts::{FRAC_PI_6, PI};

use serde::{Deserialize, Serialize};

use super::face_refs::kernel_error;
use super::geom_ref::placed_at;
use super::mapping::map_params;
use super::reference::FaceRef;
use super::thread::{ThreadEnd, thread_part};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::ids::BodyUid;
use crate::kernel::{Kernel, KnurlFace, KnurlSpec};
use crate::notice::NoticePlace;
use crate::parameters::ParamId;

/// The angle of the diagonal and crossed grooves to the axis (DIN 82).
pub const KNURL_ANGLE: f64 = FRAC_PI_6;

/// The pitches of DIN 82 and ISO 13444, mm.
pub const STANDARD_PITCHES: [f64; 6] = [0.5, 0.6, 0.8, 1.0, 1.2, 1.6];

/// The grooves' depth in pitches: a 90-degree V whose tooth keeps a flat a
/// tenth of the pitch wide.
pub const DEPTH_SHARE: f64 = 0.45;

/// The fewest and the most teeth a knurl puts round a face.
pub const MIN_TEETH: u32 = 6;
pub const MAX_TEETH: u32 = 2000;

/// The form of a knurl (DIN 82, ISO 13444).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnurlForm {
    /// RAA: grooves along the axis.
    Straight,
    /// RBL: grooves winding as a left-hand thread's.
    DiagonalLeft,
    /// RBR: grooves winding as a right-hand thread's.
    DiagonalRight,
    /// RGE: both diagonal sets, raised points.
    CrossedRaised,
    /// RGV: both diagonal sets, sunken points.
    CrossedSunken,
}

impl KnurlForm {
    /// The grooves' angle to the axis.
    pub fn angle(self) -> f64 {
        if self == Self::Straight {
            0.0
        } else {
            KNURL_ANGLE
        }
    }

    /// The standard's letters.
    pub fn designation(self) -> &'static str {
        match self {
            Self::Straight => "RAA",
            Self::DiagonalLeft => "RBL",
            Self::DiagonalRight => "RBR",
            Self::CrossedRaised => "RGE",
            Self::CrossedSunken => "RGV",
        }
    }

    fn kernel(self) -> crate::kernel::KnurlForm {
        match self {
            Self::Straight => crate::kernel::KnurlForm::Straight,
            Self::DiagonalLeft => crate::kernel::KnurlForm::DiagonalLeft,
            Self::DiagonalRight => crate::kernel::KnurlForm::DiagonalRight,
            Self::CrossedRaised => crate::kernel::KnurlForm::CrossedRaised,
            Self::CrossedSunken => crate::kernel::KnurlForm::CrossedSunken,
        }
    }
}

/// A knurl on cylindrical faces (see the module's documentation). Lengths
/// in millimetres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct KnurlDef<P = ParamId> {
    /// Cylindrical faces on the outside of their bodies.
    pub faces: Vec<FaceRef>,
    pub form: KnurlForm,
    /// Across the grooves on the face.
    pub pitch: P,
    /// A part of each face, `length` long from `offset`, measured from
    /// `location`; the whole face without.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub length: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
    #[serde(default, skip_serializing_if = "ThreadEnd::is_high")]
    pub location: ThreadEnd,
}

impl<P> KnurlDef<P> {
    pub const TYPE: &'static str = "knurl";
    pub const BASE_NAME: &'static str = "Knurl";

    map_params! {
        KnurlDef {
            faces: clone,
            form: copy,
            pitch: param,
            length: option,
            offset: option,
            location: copy,
        }
    }
}

/// A knurl's teeth round a face of `diameter` at `pitch` across the
/// grooves: the whole number nearest the pitch's, the pitch that number
/// gives and the grooves' depth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KnurlSize {
    pub teeth: u32,
    pub pitch: f64,
    pub depth: f64,
}

/// The teeth that close round a face of `diameter` at about `pitch` (the
/// circumference across the grooves divided by the pitch, rounded), the
/// pitch they give and the depth; too few or too many are refused.
pub fn knurl_size(diameter: f64, pitch: f64, form: KnurlForm) -> Result<KnurlSize, String> {
    if !(pitch.is_finite() && pitch > 0.0) {
        return Err(format!(
            "the knurl's pitch must be greater than zero, got {pitch}"
        ));
    }
    let around = PI * diameter * form.angle().cos();
    let teeth = (around / pitch).round();
    if teeth < f64::from(MIN_TEETH) {
        return Err(format!(
            "the pitch is too coarse for the face: fewer than {MIN_TEETH} teeth fit round it"
        ));
    }
    if teeth > f64::from(MAX_TEETH) {
        return Err(format!(
            "the pitch is too fine for the face: more than {MAX_TEETH} teeth would go round it"
        ));
    }
    let pitch = around / teeth;
    Ok(KnurlSize {
        teeth: teeth as u32,
        pitch,
        depth: DEPTH_SHARE * pitch,
    })
}

/// A length for a message: at most four decimals.
fn mm(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl FeatureInfo for KnurlDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for face in &self.faces {
            face.add_references(&mut references);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.faces.is_empty() {
            return Err("no faces selected".to_owned());
        }
        for (i, face) in self.faces.iter().enumerate() {
            if self.faces[..i].contains(face) {
                return Err(crate::notice::placed(
                    "a face is listed more than once",
                    NoticePlace::face(face.face.to_string()),
                    format!("face {} is listed more than once", face.face),
                ));
            }
            face.check(ctx)?;
        }
        if self.offset.is_some() && self.length.is_none() {
            return Err("a knurl over the whole face has no offset".to_owned());
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        let pitch = value(self.pitch);
        if !(pitch.is_finite() && pitch > 0.0) {
            return Err(format!(
                "the knurl's pitch must be greater than zero, got {pitch}"
            ));
        }
        if let Some(length) = self.length
            && (value(length).is_nan() || value(length) <= 0.0)
        {
            return Err(format!(
                "the knurl's length must be greater than zero, got {}",
                value(length)
            ));
        }
        if let Some(offset) = self.offset
            && value(offset) < 0.0
        {
            return Err(format!(
                "the knurl's offset must not be negative, got {}",
                value(offset)
            ));
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these(self.faces.iter().map(|face| face.body)).making_own_bodies()
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for KnurlDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let pitch = ctx.positive(self.pitch)?;
        let part = thread_part(
            ctx,
            self.length,
            self.offset,
            self.location == ThreadEnd::HighEnd,
        )?;
        // The faces by body, in the order the bodies first come.
        let mut bodies: Vec<(BodyUid, K::Shape, Vec<KnurlFace>)> = Vec::new();
        for face in &self.faces {
            let shape = match bodies.iter().find(|(uid, _, _)| *uid == face.body) {
                Some((_, shape, _)) => shape.clone(),
                None => ctx.surface_body(face.body)?,
            };
            // A face a change renamed is found again (mitcad#272).
            let found = ctx.face_or(&shape, &face.face, || {
                placed_at(
                    NoticePlace::face(face.face.to_string()),
                    face.body,
                    "the body has no such face",
                    format!("body {} has no face {}", face.body, face.face),
                )
            })?;
            let placed = |said: &str, named: String| {
                placed_at(NoticePlace::face(found.to_string()), face.body, said, named)
            };
            let cylinder = ctx.kernel.face_cylinder(&shape, &found).map_err(|_| {
                placed(
                    "the face is not cylindrical: a knurl goes on the round side of a shaft",
                    format!("face {found} is not cylindrical"),
                )
            })?;
            if cylinder.internal {
                return Err(placed(
                    "the face is a hole's wall: a knurl goes on the outside of a shaft",
                    format!("face {found} is a hole's wall"),
                ));
            }
            if let Some((length, offset, _)) = part
                && offset + length > cylinder.length + 1.0e-6
            {
                return Err(placed(
                    "the knurl runs past the end of the face",
                    format!(
                        "the knurl of {} mm from {} mm runs past the end of face {found}, {} mm long",
                        mm(length),
                        mm(offset),
                        mm(cylinder.length)
                    ),
                ));
            }
            let size = knurl_size(2.0 * cylinder.radius, pitch, self.form)
                .map_err(|e| placed(&e, format!("{e} (face {found})")))?;
            // The panel says how the teeth close round the face.
            ctx.remark(
                format!(
                    "{} teeth close round the face, {} mm apart across the grooves",
                    size.teeth,
                    mm(size.pitch)
                ),
                vec![NoticePlace::face(found.to_string()).in_body(&face.body.to_string())],
            );
            let knurled = KnurlFace {
                face: found,
                teeth: size.teeth,
                depth: size.depth,
            };
            match bodies.iter_mut().find(|(uid, _, _)| *uid == face.body) {
                Some((_, _, faces)) => faces.push(knurled),
                None => bodies.push((face.body, shape, vec![knurled])),
            }
        }
        let mut changes = Vec::new();
        let mut bands = Vec::new();
        for (body, shape, faces) in &bodies {
            let knurled = ctx
                .kernel
                .knurl(
                    shape,
                    &KnurlSpec {
                        feature: ctx.uid,
                        form: self.form.kernel(),
                        angle: self.form.angle(),
                        faces,
                        part,
                    },
                )
                .map_err(kernel_error)?;
            changes.push(BodyChange::Set(*body, knurled.body));
            bands.push(knurled.band);
        }
        // The knurled bands, the panel's preview.
        let tool = if bands.len() == 1 {
            bands.pop()
        } else {
            ctx.kernel.compound(&bands).ok()
        };
        Ok(FeatureOutput {
            changes,
            tool,
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teeth_close_round_the_face() {
        // 20 mm across, straight, pitch 1: 62.83 rounds to 63.
        let size = knurl_size(20.0, 1.0, KnurlForm::Straight).unwrap();
        assert_eq!(size.teeth, 63);
        assert!((size.pitch - PI * 20.0 / 63.0).abs() < 1e-12);
        assert!((size.depth - 0.45 * size.pitch).abs() < 1e-12);
        // Crossed at 30 degrees: across the grooves 54.41 rounds to 54.
        let crossed = knurl_size(20.0, 1.0, KnurlForm::CrossedRaised).unwrap();
        assert_eq!(crossed.teeth, 54);
        assert!((crossed.pitch - PI * 20.0 * (PI / 6.0).cos() / 54.0).abs() < 1e-12);
        // Too coarse and too fine.
        assert!(
            knurl_size(2.0, 1.6, KnurlForm::Straight)
                .unwrap_err()
                .contains("too coarse")
        );
        assert!(
            knurl_size(2000.0, 0.5, KnurlForm::Straight)
                .unwrap_err()
                .contains("too fine")
        );
    }

    #[test]
    fn forms_read_by_their_names() {
        let def: KnurlDef<f64> = serde_json::from_str(
            r#"{"faces": [{"body": "F2.b0", "face": "F2:side(c1)"}], "form": "crossed_raised", "pitch": 1.0}"#,
        )
        .unwrap();
        assert_eq!(def.form, KnurlForm::CrossedRaised);
        assert_eq!(def.form.designation(), "RGE");
        assert!(def.length.is_none());
    }
}
