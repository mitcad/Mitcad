// SPDX-License-Identifier: MIT
//! A sketch's curves in an IGES file (mitcad#3540, GitHub
//! mitcad/Mitcad#1163): the wire path of a section for wire EDM or laser
//! engraving.
//!
//! - A whole-body Intersect (`sketch.project` with `section` and a whole
//!   body) puts every curve where the sketch plane cuts the body into the
//!   sketch; `export_sketch` writes the same sketch to a DXF file or, here,
//!   to an IGES file, without picking curve by curve.
//! - The curves are the ones the DXF export writes ([`export_curves`]):
//!   every curve of the sketch once in its solved geometry, the lines that
//!   stand for the sketch's axes left out, construction curves and center
//!   lines only when asked for; texts and QR codes as their outlines. Each
//!   becomes one free curve of one body named after the sketch
//!   ([`Kernel::free_curves`]), written as wire geometry: no faces, no
//!   solid, nothing of the body the section came from.
//! - In sketch coordinates, as the DXF: the sketch plane's x and y with
//!   z = 0, the sketch's origin at the file's origin; in the file's unit.

use super::{ExportBody, ExportFormat, ExportOptions, LengthUnit, invalid, kernel_error};
use crate::document::{Document, ModelError};
use crate::features::path::curve3;
use crate::features::{FeatureDef, SketchDef, SketchOutput};
use crate::ids::FeatureUid;
use crate::kernel::{Curve3, Kernel};
use crate::profile::SketchFrame;
use crate::sketch::EntityKind;
use crate::sketch::geometry::Curve2;

/// A curve a sketch export writes: whether it is a construction curve or a
/// center line (`helper`), its name for messages and its solved geometry.
pub(super) struct ExportCurve<'a> {
    pub helper: bool,
    pub name: String,
    pub curve: &'a Curve2,
}

/// The curves of a sketch an export writes (the DXF's and the IGES'):
/// every curve once, in its solved geometry, without the lines that stand
/// for the sketch's axes (mitcad#500); construction curves and center
/// lines, which are not cut, only with `construction` (mitcad#1445).
pub(super) fn export_curves<'a>(
    def: &SketchDef,
    output: &'a SketchOutput,
    construction: bool,
) -> Vec<ExportCurve<'a>> {
    def.entities
        .iter()
        .filter(|e| e.axis.is_none())
        .filter_map(|e| {
            let curve = output.solved.curves.get(&e.id)?;
            let helper = e.construction
                || matches!(
                    e.kind,
                    EntityKind::Line {
                        centerline: true,
                        ..
                    }
                );
            if helper && !construction {
                return None;
            }
            Some(ExportCurve {
                helper,
                name: e.as_ref().to_string(),
                curve,
            })
        })
        .collect()
}

impl<K: Kernel> Document<K> {
    /// Writes the curves of an evaluated sketch to an IGES file as wire
    /// geometry (mitcad#3540): the curves the DXF export writes
    /// ([`export_curves`], construction curves and center lines only with
    /// `construction`, texts and QR codes as their outlines), each one free
    /// curve of one body named after the sketch, in sketch coordinates (the
    /// sketch plane's x and y, z = 0) and in `unit`. Free-standing points
    /// are not written. Returns the number of curves.
    pub fn export_sketch_iges(
        &self,
        sketch: FeatureUid,
        path: &str,
        unit: LengthUnit,
        construction: bool,
    ) -> Result<usize, ModelError> {
        let entry = self
            .feature(sketch)
            .ok_or(ModelError::NoSuchFeature(sketch))?;
        let FeatureDef::Sketch(def) = &entry.def else {
            return Err(invalid(format!(
                "{} ({sketch}) is not a sketch",
                entry.name
            )));
        };
        if !self.status(sketch).is_some_and(|s| s.is_ok()) {
            return Err(invalid(format!(
                "{} has no result to export (it failed, is suppressed or is after the marker)",
                entry.name
            )));
        }
        let output = self
            .sketch_output(sketch)
            .ok_or_else(|| invalid(format!("{} has no result to export", entry.name)))?;
        // In the sketch's own coordinates: its plane's x and y, z = 0.
        let frame = SketchFrame::XY;
        let mut curves: Vec<Curve3> = export_curves(def, output, construction)
            .iter()
            .map(|c| curve3(&frame, c.curve))
            .collect();
        // Texts and QR codes as their outlines (mitcad#2163), the pieces
        // the DXF export writes.
        for outline in output.texts.iter() {
            for contour in &outline.contours {
                for part in &contour.parts {
                    if crate::sketch::text_explode::piece(part).is_some() {
                        curves.push(curve3(&frame, part));
                    }
                }
            }
        }
        if curves.is_empty() {
            return Err(invalid(format!("{} has no curves to export", entry.name)));
        }
        let shape = self
            .kernel()
            .free_curves(&curves)
            .map_err(|e| invalid(format!("{}: {e}", entry.name)))?;
        let options = ExportOptions {
            unit,
            ..ExportOptions::new(ExportFormat::Iges)
        };
        let body = ExportBody {
            name: &entry.name,
            color: None,
            shape: &shape,
            placements: &[],
            face_colors: &[],
        };
        self.kernel()
            .write_file(path, &[body], &options)
            .map_err(kernel_error)?;
        Ok(curves.len())
    }
}
