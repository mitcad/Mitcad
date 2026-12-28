// SPDX-License-Identifier: MIT
//! What a setup, an operation and a nest use of the design, to read: the
//! features whose geometry they name and the parameters in their values,
//! for the design's dependencies (mitcad#7223). Both come from the lists
//! the rest of the CAM uses: the references (`references.rs`) and the
//! values (`values.rs`), so a new input or value is here as soon as it is
//! listed there.

use std::collections::BTreeSet;

use super::nest::CamNest;
use super::references::{add_operation, setup_references};
use super::{CamOperation, CamSetup, CamValue, ValueKind};
use crate::features::geom_ref::GeomRef;
use crate::features::{OccurrencePath, References};
use crate::ids::{BodyUid, FeatureUid};
use crate::placed_references::{About, Named, PlacedReference};

/// What something of the design is to the setup, operation or nest that
/// uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CamUse {
    /// A setup's body, an operation's pick, a nest's part or its offcut.
    Machined,
    Fixture,
    /// The body a setup's stock is.
    Stock,
    /// The work zero's point or an axis.
    WorkZero,
    /// A toolpath pattern's direction or the axis it goes round.
    ToolpathPattern,
}

/// Geometry of the design the CAM names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CamSource {
    pub used_as: CamUse,
    /// The features that made it: a body's, those its face and its edges
    /// are named by, a sketch or construction geometry. None for an origin
    /// plane, axis or point and for fixed geometry.
    pub features: BTreeSet<FeatureUid>,
    /// The body it is, or is on.
    pub body: Option<BodyUid>,
    /// The occurrence it was picked at; empty for the root's own and for
    /// the only placement.
    pub occurrence: OccurrencePath,
}

impl CamSource {
    fn new(used_as: CamUse, reference: &PlacedReference<'_>) -> Self {
        let mut references = References::default();
        let of = |geometry: &GeomRef| match About::geometry(geometry) {
            Some(About::Body(body)) => Some(body),
            _ => None,
        };
        let body = match reference.named() {
            Named::Geometry(geometry) => {
                geometry.add_to(&mut references);
                of(&geometry)
            }
            Named::Point {
                geometry,
                copies_of,
            } => {
                geometry.add_to(&mut references);
                for body in copies_of {
                    references.body(body);
                }
                of(&geometry)
            }
            Named::Body { body, face, edges } => {
                references.body(body);
                if let Some(face) = face {
                    references.features.extend(face.features());
                }
                references.edges(&edges);
                Some(body)
            }
            Named::Feature { feature, .. } => {
                references.features.insert(feature);
                None
            }
        };
        CamSource {
            used_as,
            features: references.features,
            body,
            occurrence: reference.occurrence().cloned().unwrap_or_default(),
        }
    }
}

fn parameter_names(values: Vec<(&CamValue, ValueKind)>) -> BTreeSet<String> {
    values
        .into_iter()
        .flat_map(|(value, _)| value.parameter_names())
        .collect()
}

impl CamSetup {
    /// What the setup itself uses of the design's geometry, its operations'
    /// picks apart.
    pub fn sources(&self) -> Vec<CamSource> {
        let (mut bodies, mut fixtures) = (self.bodies.clone(), self.fixtures.clone());
        let (mut stock, mut wcs) = (self.stock.clone(), self.wcs.clone());
        let mut patterns = self.patterns.clone();
        setup_references(
            &mut bodies,
            &mut fixtures,
            &mut stock,
            &mut wcs,
            &mut patterns,
        )
        .iter()
        .map(|(used_as, reference)| CamSource::new(*used_as, reference))
        .collect()
    }

    /// The parameters its values use, those of its toolpath patterns too.
    pub fn parameters(&self) -> BTreeSet<String> {
        parameter_names(self.values())
    }
}

impl CamOperation {
    /// What its picks use of the design's geometry.
    pub fn sources(&self) -> Vec<CamSource> {
        let mut operation = self.clone();
        let mut picks = Vec::new();
        add_operation(&mut operation, &mut picks);
        picks
            .iter()
            .map(|reference| CamSource::new(CamUse::Machined, reference))
            .collect()
    }

    /// The parameters its values use.
    pub fn parameters(&self) -> BTreeSet<String> {
        parameter_names(self.values())
    }
}

impl CamNest {
    /// The bodies it nests and the sketches of its offcuts (the copies of
    /// its layout are of the same bodies).
    pub fn sources(&self) -> Vec<CamSource> {
        let mut nest = self.clone();
        nest.layout.copies.clear();
        nest.placed_references_mut()
            .iter()
            .map(|reference| CamSource::new(CamUse::Machined, reference))
            .collect()
    }
}
