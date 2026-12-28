// SPDX-License-Identifier: MIT
//! A BUILD profile whose section is a closed region of a sketch of the
//! design (mitcad#5762, GitHub #1807; `reference/build.md`, "A sketch's
//! region as a profile's section"): Profile's Custom Sketch Profile, no
//! library needed.
//!
//! The section is a source of the design as a library's part is
//! ([`LibrarySourceDef`]), its `section` naming the sketch and the region,
//! so that placing (by clicks or along sketch lines), the preview, the
//! edits of Length, Placement and Ends, the parts list and the cut list
//! treat its members as any profile's. Its design is made here, never read
//! from a library: the sketch's curves and points where the sketch solved
//! them, fixed (as a linked design's sketch comes in,
//! `document/link_references.rs`), on the XY plane with the region's
//! bounding box centred on the origin and the sketch's own x and y axes as
//! X and Y (no rotation of its own), the region with its holes extruded
//! along +Z by the length parameter `L` (1000 mm); `end_a` at the origin
//! pointing along −Z and `end_b` on a plane offset by `L`, both with x along
//! +X, as a library profile has them (`docs/libraries.md`, the profile
//! layout). Its `build` says only that it is a profile cut to length, with
//! its section's box: no system, no slots, no supplier, no material.
//!
//! The section follows its sketch. After each edit's recompute the
//! document makes each section's design again from its sketch as it is
//! then ([`DocState::follow_section_sketches`]) and recomputes, in that
//! edit's undo step, when one changed: every member of the section takes
//! the new outline, and the joints along sketch lines that keep a member's
//! section take the new one (`section_joints.rs`, mitcad#6248), so that
//! corners meet at the new size. A member's derived part reads the sketch
//! when it is evaluated ([`check_section`]): it fails, saying so, when the
//! sketch or the region is gone or the region is split, rather than keep a
//! shape the sketch no longer has, and warns when a change of the sketch
//! renamed the region (found again as Extrude finds a region, mitcad#407).
//! So the sketch comes before its members in the timeline: a member given
//! the section of a sketch drawn after it takes that sketch before it
//! ([`DocState::section_sketch_before`], mitcad#6248).

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{LibrarySourceDef, SourceDesign, SourceId};
use crate::document::{DocState, Document};
use crate::expr::{ParamSpec, Unit};
use crate::features::{EvalContext, FeatureDef, FrameDef, SketchDef, SketchOutput, ValueInput};
use crate::ids::{ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::library::LibraryRef;
use crate::profile::{ProfileRegion, SegmentGeometry};
use crate::recompute::Recomputed;
use crate::topo::RegionKey;
use crate::transform::Transform;

/// The length parameter of a section's design.
pub const SECTION_LENGTH: &str = "L";

/// The length a section's design has, and a member placed without one.
const DEFAULT_LENGTH: &str = "1000 mm";

/// The region of a sketch of the design a source is the section of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchSection {
    /// The sketch: a sketch on a plane of the design.
    pub sketch: FeatureUid,
    /// One closed region of it, with its holes.
    pub region: RegionKey,
}

/// The region a section names in its sketch now.
struct Found {
    /// Its current key and loops.
    region: ProfileRegion,
    /// Whether it has the key the section names (else a change of the
    /// sketch renamed it).
    exact: bool,
}

/// The region `key` names in a sketch's output, as a section takes it: one
/// closed region of the sketch's own curves on a plane.
fn found_region(output: &SketchOutput, key: &RegionKey) -> Result<Found, String> {
    if output.developed.is_some() {
        return Err(
            "the sketch lies on a curved face: a section is a region of a sketch on a plane"
                .to_owned(),
        );
    }
    let found = output
        .found(key)
        .ok_or("the region is no longer in its sketch")?;
    if found.regions.len() != 1 {
        return Err(
            "a change of its sketch split the region in pieces: a section is one closed region"
                .to_owned(),
        );
    }
    let region = &found.regions[0].profile;
    if region.face_bounded() {
        return Err(
            "the region is bounded by a face's edges: a section is a region of the sketch's own \
             curves"
                .to_owned(),
        );
    }
    Ok(Found {
        region: region.clone(),
        exact: found.exact,
    })
}

/// Whether `angle` is on the arc from `start` counter-clockwise to `end`
/// (the whole turn when `end` is not after `start`, as the profile's
/// samples run).
fn on_arc(angle: f64, start: f64, end: f64) -> bool {
    let sweep = if end <= start {
        end + TAU - start
    } else {
        end - start
    };
    (angle - start).rem_euclid(TAU) <= sweep + 1e-12
}

/// The region's bounding box in its sketch's coordinates: its samples
/// (which lie on its curves) and the extreme points of its arcs, circles
/// and ellipses, so that the box is exact for every curve but a spline.
fn section_box(region: &ProfileRegion) -> ([f64; 2], [f64; 2]) {
    let (mut min, mut max) = region.bounds();
    let mut take = |p: [f64; 2]| {
        for i in 0..2 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    };
    let on_ellipse = |c: [f64; 2], a: f64, b: f64, r: f64, t: f64| {
        let (x, y) = (a * t.cos(), b * t.sin());
        [
            c[0] + x * r.cos() - y * r.sin(),
            c[1] + x * r.sin() + y * r.cos(),
        ]
    };
    for segment in region.loops.iter().flat_map(|l| &l.segments) {
        match &segment.geometry {
            SegmentGeometry::Circle { center, radius, .. } => {
                take([center[0] - radius, center[1] - radius]);
                take([center[0] + radius, center[1] + radius]);
            }
            SegmentGeometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                for k in 0..4 {
                    let angle = f64::from(k) * FRAC_PI_2;
                    if on_arc(angle, *start_angle, *end_angle) {
                        take([
                            center[0] + radius * angle.cos(),
                            center[1] + radius * angle.sin(),
                        ]);
                    }
                }
            }
            SegmentGeometry::Ellipse {
                center,
                major_radius: a,
                minor_radius: b,
                rotation: r,
            } => {
                let half = [
                    (a * r.cos()).hypot(b * r.sin()),
                    (a * r.sin()).hypot(b * r.cos()),
                ];
                take([center[0] - half[0], center[1] - half[1]]);
                take([center[0] + half[0], center[1] + half[1]]);
            }
            SegmentGeometry::EllipseArc {
                center,
                major_radius: a,
                minor_radius: b,
                rotation: r,
                start_angle,
                end_angle,
            } => {
                // Where x and y are extreme along the ellipse.
                let tx = (-b * r.sin()).atan2(a * r.cos());
                let ty = (b * r.cos()).atan2(a * r.sin());
                for t in [tx, tx + PI, ty, ty + PI] {
                    if on_arc(t, *start_angle, *end_angle) {
                        take(on_ellipse(*center, *a, *b, *r, t));
                    }
                }
            }
            SegmentGeometry::Line { .. } | SegmentGeometry::BSpline { .. } => {}
        }
    }
    (min, max)
}

/// A number kept to a millionth of a millimetre, so that the design made
/// of the same sketch is the same text.
fn kept(value: f64) -> f64 {
    let kept = (value * 1e6).round() / 1e6;
    // No negative zero.
    if kept.abs() < 5e-7 { 0.0 } else { kept }
}

/// A section's design and what its `build` says of it.
struct Made {
    text: String,
    build: Value,
}

/// The `build` block of a section `size` wide and high: a profile cut to
/// length, its frames at its ends.
fn section_build(size: [f64; 2]) -> Value {
    json!({
        "role": "profile",
        "length": {"parameter": SECTION_LENGTH, "default": DEFAULT_LENGTH},
        "section": {"width": kept(size[0]), "height": kept(size[1])},
        "frames": [
            {"name": "end_a", "kind": "end"},
            {"name": "end_b", "kind": "end"},
        ],
    })
}

/// A feature definition of the model's JSON.
fn feature(value: Value) -> Result<FeatureDef<ValueInput>, String> {
    serde_json::from_value(value).map_err(|e| format!("a section's design: {e}"))
}

/// Adds a feature to a section's design; its uid.
fn add(state: &mut DocState, def: Value, name: &str) -> Result<FeatureUid, String> {
    state
        .add_feature_in(&feature(def)?, Some(name), ComponentUid::ROOT)
        .map(|added| added.uid)
        .map_err(|e| format!("a section's design: {e}"))
}

/// The design of the section the region `key` of the sketch `def`
/// (evaluated as `output`) is (see the module).
fn section_design(def: &SketchDef, output: &SketchOutput, key: &RegionKey) -> Result<Made, String> {
    let found = found_region(output, key)?;
    let (min, max) = section_box(&found.region);
    let size = [max[0] - min[0], max[1] - min[1]];
    if !(size[0] > 1e-6 && size[1] > 1e-6) {
        return Err("the region has no area".to_owned());
    }
    let centre = [kept((min[0] + max[0]) / 2.0), kept((min[1] + max[1]) / 2.0)];
    let mut sketch: SketchDef<ValueInput> =
        crate::document::link_references::linked_sketch(def, output, &Transform::IDENTITY);
    // The box's centre on the origin, the sketch's own axes as X and Y.
    sketch.frame = Some(Box::new(FrameDef {
        origin: [-centre[0], -centre[1], 0.0],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 1.0, 0.0],
    }));
    let mut state = DocState::default();
    state
        .parameters
        .add(
            ParamSpec::user(SECTION_LENGTH, DEFAULT_LENGTH, Unit::MM),
            None,
        )
        .map_err(|e| format!("a section's design: {e}"))?;
    let drawn = state
        .add_feature_in(
            &FeatureDef::<ValueInput>::Sketch(sketch),
            Some("Section"),
            ComponentUid::ROOT,
        )
        .map_err(|e| format!("a section's design: {e}"))?
        .uid;
    add(
        &mut state,
        json!({"type": "extrude",
               "profiles": [{"sketch": drawn, "region": found.region.key}],
               "extent": {"type": "distance", "distance": SECTION_LENGTH},
               "operation": "new_body"}),
        "Member",
    )?;
    // The frames as a library profile has them (docs/libraries.md):
    // end_a XY turned over, end_b on a plane offset by the length.
    add(
        &mut state,
        json!({"type": "joint_origin", "geometry": "xy", "flip": true}),
        "mount:end_a",
    )?;
    let plane = add(
        &mut state,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": SECTION_LENGTH}}),
        "End B plane",
    )?;
    add(
        &mut state,
        json!({"type": "joint_origin", "geometry": plane}),
        "mount:end_b",
    )?;
    Ok(Made {
        text: crate::file::single_file(&state),
        build: section_build(size),
    })
}

/// The sketch of a section and its definition in `state`, or why it
/// cannot be one.
fn section_sketch<'a>(
    state: &'a DocState,
    section: &SketchSection,
) -> Result<&'a SketchDef, String> {
    let entry = state
        .entry(section.sketch)
        .ok_or("the sketch is no longer in the design")?;
    match &entry.def {
        FeatureDef::Sketch(def) => Ok(def),
        FeatureDef::SpatialSketch(_) => {
            Err("a section is a region of a sketch on a plane, not of a 3D sketch".to_owned())
        }
        _ => Err("a section is a closed region of a sketch".to_owned()),
    }
}

impl<K: Kernel> Document<K> {
    /// The source of a profile whose section is a region of a sketch of
    /// the design (mitcad#5762): the design's own when it has one of that
    /// region, else a new one (not yet in the design) under the next free
    /// id, named after the sketch. Returns whether it is new. Refused,
    /// in words, for a region that is not one of the sketch's closed
    /// regions as it is now (an open outline has none), and for a sketch
    /// on a curved face or a 3D sketch.
    pub fn sketch_section_source(
        &self,
        section: &SketchSection,
    ) -> Result<(LibrarySourceDef, bool), String> {
        let state = self.state();
        if let Some(kept) = state
            .library_sources
            .iter()
            .find(|s| s.section.as_ref() == Some(section))
        {
            return Ok((kept.clone(), false));
        }
        let def = section_sketch(state, section)?;
        let output = self.sketch_output(section.sketch).ok_or(
            "the sketch does not build at this point of the timeline: a section is a region of a \
             sketch that builds",
        )?;
        // Only a closed region the sketch has now: no other one found for
        // a key it does not have.
        if output.region(&section.region).is_none() {
            return Err(
                "the region is not in the sketch: a section is one closed region of a sketch"
                    .to_owned(),
            );
        }
        let made = section_design(def, output, &section.region)?;
        let sketch_name = state
            .entry(section.sketch)
            .map(|e| e.name.clone())
            .unwrap_or_default();
        let base = format!("{sketch_name} profile");
        let taken = |name: &str| state.library_sources.iter().any(|s| s.name == name);
        let mut name = base.clone();
        let mut k = 2;
        while taken(&name) {
            name = format!("{base} ({k})");
            k += 1;
        }
        let id: SourceId = state.library_sources.next_id();
        Ok((
            LibrarySourceDef {
                id,
                library: LibraryRef {
                    // Named by its name and length as a library's
                    // profile is by its pattern.
                    designation: "{name} L={L}".to_owned(),
                    ..LibraryRef::default()
                },
                name,
                standard: String::new(),
                design: SourceDesign::new(made.text),
                build: Some(made.build),
                supplier: String::new(),
                part_number: String::new(),
                supplier_url: String::new(),
                rows: Default::default(),
                section: Some(section.clone()),
                piping: None,
            },
            true,
        ))
    }
}

impl DocState {
    /// Puts the sketch of `section` before `part`, a member's derived part
    /// that is to take that section (mitcad#6248): a member reads the
    /// sketch when it is evaluated, so a sketch drawn after the member's
    /// frame moves to just before it in the timeline, before the timeline
    /// group the member is in so that the group stays the frame's own, with
    /// the later sketches and construction geometry it is drawn on. Returns
    /// whether it moved. Refused, in words, when it needs anything else
    /// that comes after (a body made since), and when the timeline does not
    /// allow the move (as Move in the timeline checks it).
    pub fn section_sketch_before(
        &mut self,
        section: &SketchSection,
        part: FeatureUid,
    ) -> Result<bool, String> {
        let (Some(from), Some(part_at)) = (self.position(section.sketch), self.position(part))
        else {
            return Ok(false);
        };
        if from < part_at {
            return Ok(false);
        }
        let target = self
            .group_of(part)
            .map(|g| &self.groups[g].features)
            .filter(|members| !members.contains(&section.sketch))
            .and_then(|members| members.iter().filter_map(|f| self.position(*f)).min())
            .map_or(part_at, |first| first.min(part_at));
        let name = self.features[from].name.clone();
        // A feature refers only to earlier ones: one pass back finds all
        // the sketch needs.
        let mut needed = BTreeSet::from([section.sketch]);
        let mut moving = Vec::new();
        for entry in self.features[target..=from].iter().rev() {
            if !needed.contains(&entry.uid) {
                continue;
            }
            if !matches!(
                entry.def,
                FeatureDef::Sketch(_)
                    | FeatureDef::SpatialSketch(_)
                    | FeatureDef::ConstructionPlane(_)
                    | FeatureDef::ConstructionAxis(_)
                    | FeatureDef::ConstructionPoint(_)
            ) {
                return Err(format!(
                    "{name} needs {}, which comes after the profiles in the timeline: pick a \
                     section that does not need it",
                    entry.name
                ));
            }
            needed.extend(entry.def.info().references().features);
            moving.push(entry.uid);
        }
        let mut state = self.clone();
        for (k, uid) in moving.into_iter().rev().enumerate() {
            state = state.moved(uid, target + k).map_err(|e| {
                format!("{name} cannot come before the profiles in the timeline: {e}")
            })?;
        }
        *self = state;
        Ok(true)
    }

    /// Makes the design of each section of a sketch again from its sketch
    /// as `result` evaluated it (see the module), and the sections the
    /// joints keep of its members; returns whether one changed, the caller
    /// recomputing then. A section whose sketch or region is gone keeps the
    /// design it had: its members fail, saying so ([`check_section`]).
    /// Called by the document's `apply` after the step's recompute, in the
    /// step's undo step.
    pub(crate) fn follow_section_sketches<K: Kernel>(
        &mut self,
        kernel: &K,
        result: &Recomputed<K::Shape>,
    ) -> bool {
        let mut remade = Vec::new();
        for (i, source) in self.library_sources.iter().enumerate() {
            let Some(section) = &source.section else {
                continue;
            };
            let Ok(def) = section_sketch(self, section) else {
                continue;
            };
            let Some(output) = result.sketches.get(&section.sketch) else {
                continue;
            };
            let Ok(made) = section_design(def, &output.value, &section.region) else {
                continue;
            };
            let design = SourceDesign::new(made.text);
            if design.sha256 != source.design.sha256 || source.build.as_ref() != Some(&made.build) {
                remade.push((i, design, made.build));
            }
        }
        if remade.is_empty() {
            return false;
        }
        let mut changed = BTreeSet::new();
        for (i, design, build) in remade {
            let source = &mut self.library_sources.0[i];
            source.design = design;
            source.build = Some(build);
            changed.insert(source.id);
        }
        // The corners at the new size (mitcad#6248).
        self.refresh_section_joints(kernel, &changed, result);
        true
    }
}

/// What a member of a section reads of its sketch when it is evaluated
/// (`derived_part.rs`): an error, in words, when the sketch or the region
/// is gone or the region is split, and a warning when a change of the
/// sketch renamed the region. Reading the sketch keys the member's
/// evaluation on it.
pub(crate) fn check_section<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    section: &SketchSection,
) -> Result<(), String> {
    let output = ctx.sketch(section.sketch).map_err(|_| {
        "the sketch of its section is gone or does not build here: pick the section again"
            .to_owned()
    })?;
    let found = found_region(&output, &section.region)
        .map_err(|e| format!("its section: {e}: pick the section again"))?;
    if !found.exact {
        ctx.warn("a change of the sketch of its section renamed the section's region");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arc_takes_the_axis_angles_it_runs_through() {
        assert!(on_arc(0.0, 0.0, FRAC_PI_2));
        assert!(on_arc(FRAC_PI_2, 0.0, FRAC_PI_2));
        assert!(!on_arc(PI, 0.0, FRAC_PI_2));
        // From 3/4 of a turn round to 1/4: through 0.
        assert!(on_arc(0.0, 1.5 * PI, FRAC_PI_2));
        assert!(!on_arc(PI, 1.5 * PI, FRAC_PI_2));
    }

    #[test]
    fn a_kept_number_has_no_negative_zero() {
        assert_eq!(kept(-1e-9).to_bits(), 0.0_f64.to_bits());
        assert!((kept(12.345_678_9) - 12.345_679).abs() < 1e-12);
    }
}
