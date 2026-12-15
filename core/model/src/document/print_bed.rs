// SPDX-License-Identifier: MIT
//! A body's print bed face (mitcad#731): the planar face that lies on the
//! print bed, kept with the body's other attributes (`bodies.rs`) by its
//! topological name as it was assigned. It is found at the marker as a face
//! appearance's face is, so it follows the body's edits, and it applies to
//! every occurrence of the body. Setting and clearing it is an undo step
//! that recomputes nothing but print-shaped holes, whose roofs point away
//! from it (mitcad#1515), and print-bridged holes, whose recesses that open
//! toward it are bridged (mitcad#1516), and splits for the print bed, which
//! lay the body by it (mitcad#2942).
//!
//! A body's print orientation (mitcad#2910) is that face, or else a
//! direction in the body's own coordinates that points down onto the bed
//! (`BodyAttributes::print_down`): a body has one or the other. A direction
//! needs no face, so it stays as it is where the body's faces change with
//! the design's options. [`Document::print_bed_down`] gives either as the
//! direction down; the export, the print plates, print-shaped holes,
//! filament changes and Print Analysis take it from there.
//!
//! The 3D print export turns the bodies onto it (`exchange/bed.rs`), and
//! Print Analysis starts from it. A face that is gone or no longer planar
//! stays kept (an undo or another edit may bring it back): the `bodies`
//! query and the export say why it cannot be used. So does a surface
//! body's (one that became a surface body, or stored so in a file): it is
//! not printed, and the export leaves it out (mitcad#737).

use std::str::FromStr;

use serde_json::{Value, json};

use super::{Document, ModelError, invalid};
use crate::datum::DatumPlane;
use crate::exchange::BodyKind;
use crate::features::FeatureDef;
use crate::features::geom_ref::GeomRef;
use crate::features::renamed::faces_found;
use crate::ids::BodyUid;
use crate::kernel::{FaceInfo, Kernel, KernelError};
use crate::topo::FaceName;

/// Why a print bed face whose face the body no longer has cannot be used.
pub(crate) const GONE: &str = "the print bed face is gone";
/// Why a print bed face that is no longer planar cannot be used.
pub(crate) const NOT_PLANAR: &str = "the print bed face is not planar";
/// Why the print bed face of a body that is not printed (a surface body,
/// or a body that became one, or one stored so in a file) is not used.
pub(crate) const NOT_PRINTED: &str = "a surface body is not printed";

/// What a body's print orientation is set to (mitcad#2910): the face that
/// lies on the print bed (its topological name as assigned), or a
/// direction in the body's own coordinates that points down onto the bed
/// (a unit vector). A face follows the body's edits by its name; a
/// direction does not depend on the body's faces, so it stays where an
/// option of the design changes them.
#[derive(Debug, Clone, PartialEq)]
pub enum PrintOrientation {
    Face(String),
    Down([f64; 3]),
}

impl PrintOrientation {
    /// A text that is the same exactly when the orientation is: the face's
    /// name, or the direction's bits (what a result that used it read,
    /// `recompute::Read::PrintBed`).
    pub(crate) fn key(&self) -> String {
        match self {
            Self::Face(face) => face.clone(),
            Self::Down(down) => {
                let [x, y, z] = down.map(f64::to_bits);
                format!("down {x:016x} {y:016x} {z:016x}")
            }
        }
    }

    /// A body's orientation in its attributes, None without one.
    pub(crate) fn of(attributes: &super::BodyAttributes) -> Option<Self> {
        match (&attributes.print_bed_face, attributes.print_down) {
            (Some(face), _) => Some(Self::Face(face.clone())),
            (None, Some(down)) => Some(Self::Down(down.0)),
            (None, None) => None,
        }
    }
}

/// How a body lies on the print bed by its print orientation, in its own
/// coordinates (mitcad#2910).
#[derive(Debug, Clone, PartialEq)]
pub struct PrintBedDown {
    /// The face's name as assigned; None for a direction.
    pub face: Option<String>,
    /// Down onto the bed: a face's outward normal, or the direction; unit.
    pub down: [f64; 3],
    /// A point of the bed: of the face's plane; None for a direction, by
    /// which the body lies on its lowest point.
    pub through: Option<[f64; 3]>,
}

/// A body's print bed face at the timeline marker.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintBedFace {
    /// The face's name as it was assigned.
    pub face: String,
    /// A name of each face of the body the assigned name finds now (its
    /// own, or that of the face renamed since); empty when it is gone.
    pub faces: Vec<String>,
    /// Its plane in the body's own coordinates (the normal the face's
    /// outward one), or why it cannot lie on the bed.
    pub plane: Result<DatumPlane, String>,
}

/// A face's names that are face names.
fn face_names(face: &FaceInfo) -> Vec<FaceName> {
    face.names
        .iter()
        .filter_map(|n| FaceName::from_str(n).ok())
        .collect()
}

impl<K: Kernel> Document<K> {
    /// A body's print bed face at the marker, or None when it has none.
    pub fn print_bed_face(&self, uid: BodyUid) -> Option<PrintBedFace> {
        let attributes = self.state.body_attributes.get(&uid)?;
        let face = attributes.print_bed_face.clone()?;
        let (faces, mut found) = self.find_print_bed_face(uid, &face);
        // A body that is not printed keeps its face (it may become a solid
        // again), which is not used meanwhile (mitcad#737).
        if found.is_ok() && !self.printed_body(uid) {
            found = Err(NOT_PRINTED.to_owned());
        }
        Some(PrintBedFace {
            face,
            faces,
            plane: found,
        })
    }

    /// A body's print orientation as assigned (mitcad#2910): its print
    /// bed face, or its direction; None without one. A piece of a Split for
    /// the print bed without one of its own has its body's as a direction
    /// (mitcad#2942, `bed_split.rs`).
    pub fn print_orientation(&self, uid: BodyUid) -> Option<PrintOrientation> {
        self.state
            .body_attributes
            .get(&uid)
            .and_then(PrintOrientation::of)
            .or_else(|| self.bed_piece_orientation(uid))
    }

    /// How a body lies on the bed by its print orientation at the marker
    /// (mitcad#2910): down onto the bed in its own coordinates (its print
    /// bed face's outward normal, or its direction), or why it cannot lie
    /// so (a face that is gone or not planar, a body that is not printed);
    /// None without an orientation.
    pub fn print_bed_down(&self, uid: BodyUid) -> Option<Result<PrintBedDown, String>> {
        match self.print_orientation(uid)? {
            PrintOrientation::Face(_) => {
                let bed = self.print_bed_face(uid)?;
                Some(bed.plane.map(|plane| PrintBedDown {
                    face: Some(bed.face),
                    down: plane.normal(),
                    through: Some(plane.origin),
                }))
            }
            PrintOrientation::Down(down) => Some(if self.body_shape(uid).is_none() {
                Err(format!("body {uid} does not exist at the timeline marker"))
            } else if !self.printed_body(uid) {
                Err(NOT_PRINTED.to_owned())
            } else {
                Ok(PrintBedDown {
                    face: None,
                    down,
                    through: None,
                })
            }),
        }
    }

    /// Sets a body's print orientation (mitcad#2910): a planar face of the
    /// body at the marker that lies on the bed, or a direction (any
    /// length) in the body's own coordinates that points down onto it; it
    /// replaces the one the body has. None takes it away. One undo step,
    /// which recomputes nothing but print-shaped holes (as
    /// [`Self::set_print_bed_face`]), unless nothing changes.
    pub fn set_print_orientation(
        &mut self,
        uid: BodyUid,
        orientation: Option<PrintOrientation>,
    ) -> Result<(), ModelError> {
        let mut attributes = self.body_attributes(uid);
        match orientation {
            Some(PrintOrientation::Face(face)) => {
                attributes.print_bed_face = Some(self.check_print_bed_face(uid, &face)?);
                attributes.print_down = None;
            }
            Some(PrintOrientation::Down(direction)) => {
                self.body_shape(uid).ok_or_else(|| {
                    invalid(format!("body {uid} does not exist at the timeline marker"))
                })?;
                if !self.printed_body(uid) {
                    return Err(invalid(format!(
                        "{} is no solid or mesh body: it is not printed",
                        self.body_name(uid)
                    )));
                }
                let down = super::PrintDown::of(direction).ok_or_else(|| {
                    invalid("the direction down onto the print bed must have a length")
                })?;
                attributes.print_bed_face = None;
                attributes.print_down = Some(down);
            }
            None => {
                attributes.print_bed_face = None;
                attributes.print_down = None;
            }
        }
        let verb = if attributes.print_bed_face.is_some() || attributes.print_down.is_some() {
            "Set Print Orientation of"
        } else {
            "Clear Print Orientation of"
        };
        let print_shaped = self.print_shaped_holes();
        self.set_attributes_with(uid, verb, attributes, print_shaped)
    }

    /// The direction down that Print Analysis takes for `bodies` when it
    /// is given neither a bed face nor a direction (mitcad#2910): when the
    /// one body among them with a usable print orientation has a
    /// direction, that direction in design coordinates, where the body is
    /// printed from (its first shown placement); None otherwise, for the
    /// design's −Z. A print bed face is the analysis' own `bed_face`
    /// instead, which the application fills in from it.
    pub fn print_analysis_down(&self, bodies: &[BodyUid]) -> Option<[f64; 3]> {
        let mut found: Option<(BodyUid, PrintBedDown)> = None;
        for &uid in bodies {
            if found.as_ref().is_some_and(|(first, _)| *first == uid) {
                continue; // a body listed twice is one body
            }
            if let Some(Ok(bed)) = self.print_bed_down(uid) {
                if found.is_some() {
                    return None; // several: the design's −Z
                }
                found = Some((uid, bed));
            }
        }
        let (uid, bed) = found?;
        if bed.face.is_some() {
            return None;
        }
        let placement = self.print_placements(&[uid])[0];
        mitcad_vec3::unit(placement.apply_vector(bed.down))
    }

    /// Whether the design has print-shaped or print-bridged holes, which
    /// take their direction from the bed (mitcad#1515, mitcad#1516), or
    /// splits for the print bed, which lay their bodies by it
    /// (mitcad#2942): a change of a print orientation evaluates them again.
    fn print_shaped_holes(&self) -> bool {
        self.state.has_bed_splits()
            || self.state.features.iter().any(|entry| {
                matches!(&entry.def, FeatureDef::Hole(hole)
                if !hole.print_shape.is_round() || !hole.print_bridging.is_none())
            })
    }

    /// A body's print orientation in the `bodies` query (mitcad#2910):
    /// `face` (as assigned) and `faces` (those it finds at the marker), or
    /// `down` (the direction in the body's own coordinates); with `error`
    /// when it cannot lie on the bed. None without one.
    pub fn print_orientation_json(&self, uid: BodyUid) -> Option<Value> {
        let mut value = match self.print_orientation(uid)? {
            PrintOrientation::Face(_) => {
                let bed = self.print_bed_face(uid)?;
                json!({"face": bed.face, "faces": bed.faces})
            }
            PrintOrientation::Down(down) => json!({"down": down}),
        };
        if let Some(Err(error)) = self.print_bed_down(uid) {
            value["error"] = json!(error);
        }
        Some(value)
    }

    /// The faces of the body a print bed face's name finds at the marker,
    /// and its plane, or why it cannot lie on the bed.
    fn find_print_bed_face(
        &self,
        uid: BodyUid,
        face: &str,
    ) -> (Vec<String>, Result<DatumPlane, String>) {
        let Some(shape) = self.body_shape(uid) else {
            let missing = format!("body {uid} does not exist at the timeline marker");
            return (Vec::new(), Err(missing));
        };
        let Ok(name) = FaceName::from_str(face) else {
            return (Vec::new(), Err(GONE.to_owned()));
        };
        let reference = GeomRef::Face {
            body: uid,
            face: name.clone(),
        };
        let Ok(listed) = self.kernel().faces(shape) else {
            // A kernel that cannot list the faces: the plane alone.
            return (Vec::new(), self.resolve_plane(&reference));
        };
        let names: Vec<Vec<FaceName>> = listed.iter().map(face_names).collect();
        let found = faces_found(&names, &name);
        if found.is_empty() {
            return (Vec::new(), Err(GONE.to_owned()));
        }
        let faces: Vec<String> = found.iter().map(|(_, n)| n.to_string()).collect();
        // The face is there: a surface that is no plane is not planar; a
        // plane that cannot be resolved says why itself (a renamed face
        // that two faces fit alike).
        let planar = found.iter().all(|(i, _)| listed[*i].surface == "plane");
        let resolved = self.resolve_plane(&reference);
        let plane = if planar {
            resolved
        } else {
            resolved.map_err(|_| NOT_PLANAR.to_owned())
        };
        (faces, plane)
    }

    /// Sets the face of a body that lies on the print bed, a planar face of
    /// the body at the marker by its topological name (a body has one: it
    /// replaces another), or with None takes it away: one undo step, which
    /// recomputes nothing but print-shaped holes (mitcad#1515), unless
    /// nothing changes.
    pub fn set_print_bed_face(
        &mut self,
        uid: BodyUid,
        face: Option<&str>,
    ) -> Result<(), ModelError> {
        let assigned = face
            .map(|face| self.check_print_bed_face(uid, face))
            .transpose()?;
        let verb = if assigned.is_some() {
            "Set Print Bed Face of"
        } else {
            "Clear Print Bed Face of"
        };
        let mut attributes = self.body_attributes(uid);
        attributes.print_bed_face = assigned;
        // The face is the body's print orientation: it replaces a direction,
        // and clearing it clears the orientation (mitcad#2910).
        attributes.print_down = None;
        // Print-shaped holes take their roofs' direction from the bed
        // (mitcad#1515), print-bridged holes whether their recesses open toward it
        // (mitcad#1516): they are evaluated again, the rest stays.
        let print_shaped = self.print_shaped_holes();
        self.set_attributes_with(uid, verb, attributes, print_shaped)
    }

    /// The canonical name of a face that can lie on the bed, or why not: it
    /// must be a planar face of a body at the marker that is printed (a
    /// solid or a mesh body).
    fn check_print_bed_face(&self, uid: BodyUid, face: &str) -> Result<String, ModelError> {
        let shape = self
            .body_shape(uid)
            .ok_or_else(|| invalid(format!("body {uid} does not exist at the timeline marker")))?;
        if !self.printed_body(uid) {
            return Err(invalid(format!(
                "{} is no solid or mesh body: it is not printed",
                self.body_name(uid)
            )));
        }
        let name = FaceName::from_str(face.trim())
            .map_err(|e| invalid(format!("{face} is no face name: {e}")))?;
        match self.kernel().count_faces(shape, &name) {
            Ok(0) => {
                return Err(invalid(format!(
                    "{} has no face {name} at the timeline marker",
                    self.body_name(uid)
                )));
            }
            Ok(_) | Err(KernelError::Unsupported(_)) => {}
            Err(e) => return Err(invalid(e.to_string())),
        }
        let canonical = name.to_string();
        let reference = GeomRef::Face {
            body: uid,
            face: name,
        };
        let plane = self
            .resolve_plane(&reference)
            .map_err(|e| invalid(format!("the print bed face must be a planar face: {e}")));
        plane.map(|_| canonical)
    }

    /// Whether a body at the marker is printed: a solid or a mesh body (a
    /// kernel that cannot tell takes every body).
    pub(crate) fn printed_body(&self, uid: BodyUid) -> bool {
        let Some(shape) = self.body_shape(uid) else {
            return false;
        };
        match self.kernel().body_kind(shape) {
            Ok(kind) => matches!(kind, BodyKind::Solid | BodyKind::Mesh),
            Err(_) => true,
        }
    }

    /// A body's print bed face in the `bodies` query: `face` (as assigned),
    /// `faces` (those it finds at the marker) and `error` (why it cannot
    /// lie on the bed, when it cannot); None without one.
    pub fn print_bed_face_json(&self, uid: BodyUid) -> Option<Value> {
        let bed = self.print_bed_face(uid)?;
        let mut value = json!({"face": bed.face, "faces": bed.faces});
        if let Err(error) = &bed.plane {
            value["error"] = json!(error);
        }
        Some(value)
    }
}
