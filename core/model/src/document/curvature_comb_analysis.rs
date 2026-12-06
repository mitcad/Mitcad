// SPDX-License-Identifier: MIT
//! Curvature Comb kept in the document (mitcad#3636): the curvature combs
//! of picked sketch curves (of 2D and 3D sketches) and edges, with their
//! Density, Scale and an optional Radius Limit, listed in the browser's
//! Analysis folder and saved in the design file as the other analyses
//! (`analyses.rs`). The combs, their tightest bends and the portions under
//! the limit are the `curvature_comb` query's (`model-api`,
//! `crate::curvature_comb`); here are the definition and its checks.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use super::Document;
use crate::curvature_comb::{DEFAULT_TEETH, MAX_TEETH, MIN_TEETH};
use crate::features::geom_ref::GeomRef;
use crate::features::{FeatureDef, OccurrencePath};
use crate::ids::ComponentUid;
use crate::joints::path_component;
use crate::kernel::Kernel;

fn default_teeth() -> usize {
    DEFAULT_TEETH
}

fn default_size() -> f64 {
    1.0
}

fn is_default_teeth(teeth: &usize) -> bool {
    *teeth == DEFAULT_TEETH
}

fn is_default_size(size: &f64) -> bool {
    *size == 1.0
}

/// A Curvature Comb analysis (mitcad#3636): the combs of `curves` with
/// `teeth` teeth each, the longest tooth `size` times a quarter of the
/// curves' size, and with a `limit` the portions whose radius is under it
/// marked. Its own settings: a later change of the command's or the sketch
/// palettes' Density and Scale leaves it as it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurvatureCombAnalysis {
    /// The combed curves, in the order picked.
    pub curves: Vec<CombPick>,
    /// Teeth per curve (Density), from 2 to 1000.
    #[serde(default = "default_teeth", skip_serializing_if = "is_default_teeth")]
    pub teeth: usize,
    /// The longest tooth's length (Scale): 1 is a quarter of the curves'
    /// size.
    #[serde(default = "default_size", skip_serializing_if = "is_default_size")]
    pub size: f64,
    /// The portions whose radius is under this (mm) are marked; none: no
    /// portion is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<f64>,
}

/// A curve of a Curvature Comb: a sketch curve (`{"sketch": "F1", "curve":
/// "c3"}`, of a 2D or a 3D sketch) or an edge (`{"body": "F2.b0", "edge":
/// "E{…}"}`), with the `occurrence` that places it when its component is
/// placed more than once (`"O1/O4"`); none: its component's only placement.
#[derive(Debug, Clone, PartialEq)]
pub struct CombPick {
    pub reference: GeomRef,
    pub occurrence: Option<OccurrencePath>,
}

impl Serialize for CombPick {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut value = serde_json::to_value(&self.reference).map_err(serde::ser::Error::custom)?;
        if let (Some(occurrence), Some(map)) = (&self.occurrence, value.as_object_mut()) {
            map.insert("occurrence".to_owned(), Value::from(occurrence.to_string()));
        }
        value.serialize(s)
    }
}

impl<'de> Deserialize<'de> for CombPick {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut value = Value::deserialize(d)?;
        let occurrence = match value.as_object_mut().and_then(|m| m.remove("occurrence")) {
            None | Some(Value::Null) => None,
            Some(path) => Some(
                serde_json::from_value::<OccurrencePath>(path).map_err(serde::de::Error::custom)?,
            ),
        };
        let reference = GeomRef::from_value(value).map_err(serde::de::Error::custom)?;
        Ok(Self {
            reference,
            occurrence: occurrence.filter(|path| !path.is_empty()),
        })
    }
}

impl CurvatureCombAnalysis {
    /// Why the settings cannot be kept, if they cannot (not the geometry).
    pub(super) fn check(&self) -> Result<(), String> {
        if self.curves.is_empty() {
            return Err("the curvature comb needs a sketch curve or an edge".to_owned());
        }
        for pick in &self.curves {
            match &pick.reference {
                GeomRef::Edge { .. } => {}
                GeomRef::SketchCurves { curves, .. } if curves.len() == 1 => {}
                other => {
                    return Err(
                        other.error(|what| format!("{what} is not a sketch curve or an edge"))
                    );
                }
            }
        }
        check_comb_settings(self.teeth, self.size)?;
        match self.limit {
            Some(limit) => check_comb_limit(limit),
            None => Ok(()),
        }
    }
}

/// Why a comb's Density and Scale are not ones: 2 to 1000 teeth, a size
/// above 0.
pub fn check_comb_settings(teeth: usize, size: f64) -> Result<(), String> {
    if !(MIN_TEETH..=MAX_TEETH).contains(&teeth) {
        return Err(format!(
            "the density must be from {MIN_TEETH} to {MAX_TEETH} teeth, got {teeth}"
        ));
    }
    if !(size.is_finite() && size > 0.0) {
        return Err(format!("the scale must be greater than zero, got {size}"));
    }
    Ok(())
}

/// Why a comb's radius limit (mm) is not one: greater than zero.
pub fn check_comb_limit(limit: f64) -> Result<(), String> {
    if limit > 0.0 && limit.is_finite() {
        Ok(())
    } else {
        Err(format!(
            "the radius limit must be greater than zero, got {limit}"
        ))
    }
}

impl<K: Kernel> Document<K> {
    /// Why a curvature comb's curves are not there at the marker, if they
    /// are not (mitcad#3636): in words, how many of them are gone, with
    /// what to do. A sketch curve is gone when its sketch is not computed
    /// at the marker or has no such curve, an edge when its body is not
    /// there or has no such edge, and either when its occurrence no longer
    /// places its component.
    pub fn curvature_comb_check(&self, def: &CurvatureCombAnalysis) -> Result<(), String> {
        let gone = def
            .curves
            .iter()
            .filter(|pick| !self.comb_pick_found(pick))
            .count();
        match gone {
            0 => Ok(()),
            1 => Err(
                "one of its curves is not in the design at the timeline marker: \
                 edit the analysis to choose its curves again"
                    .to_owned(),
            ),
            n => Err(format!(
                "{n} of its curves are not in the design at the timeline marker: \
                 edit the analysis to choose its curves again"
            )),
        }
    }

    fn comb_pick_found(&self, pick: &CombPick) -> bool {
        let component = match &pick.reference {
            GeomRef::SketchCurves { sketch, curves } => {
                let [curve] = curves.as_slice() else {
                    return false;
                };
                let Some(entry) = self.feature(*sketch) else {
                    return false;
                };
                let found = match &entry.def {
                    FeatureDef::Sketch(_) => self
                        .sketch_output(*sketch)
                        .is_some_and(|output| output.solved.curves.contains_key(curve)),
                    FeatureDef::SpatialSketch(_) => {
                        self.spatial_sketch(*sketch).is_some_and(|output| {
                            output.is_solved() && output.curves.contains_key(curve)
                        })
                    }
                    _ => false,
                };
                if !found {
                    return false;
                }
                entry.component
            }
            GeomRef::Edge { body, edge } => {
                let Some(shape) = self.body_shape(*body) else {
                    return false;
                };
                if self.kernel().count_edges(shape, edge) == 0 {
                    return false;
                }
                match self.body_component(*body) {
                    Some(component) => component,
                    None => return false,
                }
            }
            _ => return false,
        };
        match &pick.occurrence {
            None => true,
            Some(path) => {
                path_component(self.assembly(), ComponentUid::ROOT, &path.0).ok() == Some(component)
            }
        }
    }
}
