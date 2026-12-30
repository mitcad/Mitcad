// SPDX-License-Identifier: MIT
//! The guide curves and the drawn profile of a wingtip outside an evaluation
//! (mitcad#7785, `features/wing/tip_geometry.rs`): as they are at the
//! timeline's marker, for what tells the numbers of a wing that a panel is
//! still open on.

use super::Document;
use crate::features::PathRef;
use crate::features::path::{CurvePath, SketchResult, chain};
use crate::features::wing::{TipGeometry, WingDef, drawn_profile, guide_points};
use crate::kernel::Kernel;
use crate::profile::SketchFrame;
use crate::sweeps::PathCurve;
use crate::topo::TopoName;

impl<K: Kernel> Document<K> {
    /// What the wingtip of `def`, a wing with its root in `frame`, is made of
    /// beside its values; None for one that takes nothing.
    pub fn tip_geometry<P>(
        &self,
        def: &WingDef<P>,
        frame: &SketchFrame,
    ) -> Result<Option<TipGeometry>, String> {
        let Some(tip) = def.wingtip.as_deref().filter(|tip| tip.needs_geometry()) else {
            return Ok(None);
        };
        let mut found = TipGeometry::default();
        if let Some([leading, trailing]) = tip.guides() {
            found.guides = Some([
                guide_points(frame, &self.guide_curves(leading)?)?,
                guide_points(frame, &self.guide_curves(trailing)?)?,
            ]);
        }
        if let Some(profile) = tip.sketch_profile() {
            let sketch = self
                .sketch_output(profile.sketch)
                .ok_or("the sketch of the wingtip's end profile has no result")?;
            let region = sketch.resolved(&profile.region).ok_or(
                "the sketch no longer has the closed profile that the wingtip ends with: choose \
                 it again",
            )?;
            found.profile = Some(drawn_profile(frame, &sketch.frame, region)?);
        }
        Ok(Some(found))
    }

    fn guide_curves(&self, path: &CurvePath) -> Result<Vec<PathCurve>, String> {
        if let Some(sketch) = path.curve_sketch() {
            let entry = self
                .feature(sketch)
                .ok_or("the sketch of a guide curve of the wingtip is not there")?;
            return path.resolve_from(&SketchResult {
                def: &entry.def,
                name: &entry.name,
                planar: self.sketch_output(sketch),
                spatial: self.spatial_sketch(sketch),
            });
        }
        match path {
            CurvePath::Path(PathRef::FeatureCurve(feature)) => Ok(self
                .feature_curve(*feature)
                .ok_or("a guide curve of the wingtip has no result")?
                .to_vec()),
            CurvePath::Path(PathRef::Edges {
                body,
                edges,
                openings,
            }) if openings.is_empty() => {
                let missing = "an edge that is a guide curve of the wingtip is not there";
                let shape = self.body_shape(*body).ok_or(missing)?;
                let mut pieces = Vec::with_capacity(edges.len());
                for edge in edges {
                    let curves = self
                        .kernel()
                        .curves_of(shape, &TopoName::Edge(edge.clone()))
                        .map_err(|error| format!("a guide curve of the wingtip: {error}"))?;
                    pieces.push(PathCurve {
                        name: edge.to_string(),
                        curve: curves.into_iter().next().ok_or(missing)?,
                    });
                }
                chain(pieces)
            }
            _ => Err(
                "the numbers of this wingtip are known when the wing is made: its guide curves \
                 are neither a sketch's curves nor named edges"
                    .to_owned(),
            ),
        }
    }
}
