// SPDX-License-Identifier: MIT
//! The values single feature types give besides bodies (mitcad#6462): a
//! pulley's frames, a curve feature's curve, a weld's or a flexible item's
//! measures. [`Extras`] goes whole from the feature's
//! [`FeatureOutput`](super::FeatureOutput) to its cached result
//! (`recompute::Output`), so a new value is a field here and a line in
//! [`Extras::is_stored`], which does not compile without it.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::derived_part::{Mounts, Tilt};
use super::{
    BendBoardOutput, FlexOutput, KerfCutsOutput, RouterRun, SpatialSketchOutput, component_pattern,
    construction, path, pocket_insert,
};
use crate::parameters::ParamId;
use crate::sweeps::PathCurve;
use crate::transform::Transform;

/// What single feature types give besides bodies (the module comment);
/// nothing by default.
#[derive(Debug, Clone, Default)]
pub struct Extras {
    /// The mount frames of a derived part (mitcad#375), gear, pulley,
    /// printable bearing, shaft spline, edge frame, end cap or table
    /// pattern, by name, in its component's coordinates; None without any.
    pub mounts: Option<Mounts>,
    /// The bodies of its source's design that a derived part's bodies are,
    /// by body number (`Instance::source_key`, mitcad#6301), empty for a
    /// number no body has now: a component linked with options records
    /// them, so that each body keeps its number (mitcad#6305).
    pub source_bodies: Vec<String>,
    /// The names a derived part's bodies have in its source's design, by
    /// body number (mitcad#6286): a component linked with options gives
    /// them to its bodies.
    pub source_names: Vec<String>,
    /// A derived part's evaluated cut directions, end A then end B.
    pub end_tilts: [Option<Tilt>; 2],
    /// The values of reference parameters the feature measured (a bound
    /// length, mitcad#375): the features after it use them.
    pub measured: Vec<(ParamId, f64)>,
    /// The 3D curve of an Intersection Curve (mitcad#1405) or another curve
    /// feature, a cosmetic weld or a Move of curves, in its component's
    /// coordinates: its pieces in order, each running along it. Later
    /// features take it as a path.
    pub curve: Option<Arc<Vec<PathCurve>>>,
    /// The 3D Equation Curve each piece of `curve` is made from, in the
    /// order of its pieces, where any is (a Composite Curve's,
    /// mitcad#3866): what a path along the curve checks those pieces with
    /// (`path::equation_sources`). None: no piece is.
    pub(crate) curve_equations: Option<Vec<Option<path::EquationSource>>>,
    /// What a 3D sketch's evaluation gave (mitcad#1521): its frame, solved
    /// points and lines and status, or its failure without geometry.
    pub spatial: Option<Arc<SpatialSketchOutput>>,
    /// What a Flex item's evaluation found (mitcad#1713): its nodes where
    /// they are, its route and the route's problems, also when its solid
    /// failed.
    pub flex: Option<Arc<FlexOutput>>,
    /// What a Kerf Cuts feature's evaluation found (mitcad/Mitcad#964): its
    /// layout and the board, also when its cut failed.
    pub kerf_cuts: Option<Arc<KerfCutsOutput>>,
    /// What a Bend Board's evaluation found: its hinges, segment transforms
    /// and reports, also when its bend failed.
    pub bend_board: Option<Arc<BendBoardOutput>>,
    /// Where a construction plane or axis is drawn when its resize handles
    /// set no size (mitcad#1827): at the size and shape of what it is made
    /// from; None when nothing measures.
    pub drawn: Option<construction::DrawnExtent>,
    /// Where Plane Along Path's path begins and ends as the plane reaches
    /// them (mitcad#3529): its preview's markers at Distance 0 and 1.
    pub path_limits: Option<construction::PathLimits>,
    /// What the Router Edge milling operation runs of a Router Edge
    /// (mitcad#2604, step 7): its bit and centre lines.
    pub router: Option<Arc<RouterRun>>,
    /// A Pocket Insert's seating frames, prepared before its cut is
    /// applied: the joint's and the preview's.
    pub pocket_joint: Option<pocket_insert::PocketJointFrames>,
    /// The sources of a Mirror of components whose copies came out turned,
    /// not mirrored (mitcad#5521): the document gives each a mirrored
    /// component of its own.
    pub(crate) unmirrored: Vec<component_pattern::Unmirrored>,
    /// The folds between the faces of a Flatten's flat body (mitcad#6260):
    /// Export Face as DXF writes them as bend lines.
    pub folds: Vec<crate::kernel::FlattenFold>,
}

impl Extras {
    /// A feature's curve alone.
    pub(crate) fn of_curve(curve: Vec<PathCurve>) -> Self {
        Self {
            curve: Some(Arc::new(curve)),
            ..Self::default()
        }
    }

    /// Mount frames alone.
    pub(crate) fn of_mounts(mounts: BTreeMap<String, Transform>) -> Self {
        Self {
            mounts: (!mounts.is_empty()).then(|| Arc::new(mounts)),
            ..Self::default()
        }
    }

    /// Measured reference parameters alone.
    pub(crate) fn of_measured(measured: Vec<(ParamId, f64)>) -> Self {
        Self {
            measured,
            ..Self::default()
        }
    }

    /// Adds a mount frame.
    pub(crate) fn mount(&mut self, name: &str, frame: Transform) {
        let mounts = self.mounts.get_or_insert_with(Arc::default);
        Arc::make_mut(mounts).insert(name.to_owned(), frame);
    }

    /// Whether the result store gives them all back (`store::restore`): a
    /// result with a value it would leave out is evaluated again at each
    /// open instead. Every field has its answer here: `_` for one the store
    /// writes, else that the feature did not give it.
    pub(crate) fn is_stored(&self) -> bool {
        let Self {
            mounts: _,
            source_bodies,
            source_names,
            end_tilts,
            measured,
            curve,
            curve_equations,
            spatial,
            flex,
            kerf_cuts,
            bend_board,
            drawn,
            path_limits,
            router,
            pocket_joint,
            unmirrored,
            folds,
        } = self;
        source_bodies.is_empty()
            && source_names.is_empty()
            && end_tilts.iter().all(Option::is_none)
            && measured.is_empty()
            && curve.is_none()
            && curve_equations.is_none()
            && spatial.is_none()
            && flex.is_none()
            && kerf_cuts.is_none()
            && bend_board.is_none()
            && drawn.is_none()
            && path_limits.is_none()
            && router.is_none()
            && pocket_joint.is_none()
            && unmirrored.is_empty()
            && folds.is_empty()
    }

    /// Whether the feature gave none of them.
    pub(crate) fn is_empty(&self) -> bool {
        self.mounts.is_none() && self.is_stored()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The store takes frames and passes by what it would lose.
    #[test]
    fn the_store_takes_only_what_it_gives_back() {
        let none = Extras::default();
        assert!(none.is_empty() && none.is_stored());
        let mut frames = Extras::default();
        frames.mount("bore", Transform::IDENTITY);
        assert!(frames.is_stored() && !frames.is_empty());
        let lost = [
            Extras::of_curve(Vec::new()),
            Extras {
                source_bodies: vec![String::new()],
                ..Extras::default()
            },
            Extras {
                source_names: vec!["Body1".to_owned()],
                ..Extras::default()
            },
            Extras {
                end_tilts: [Some(Tilt::default()), None],
                ..Extras::default()
            },
            Extras {
                curve_equations: Some(Vec::new()),
                ..Extras::default()
            },
        ];
        for extras in lost {
            assert!(!extras.is_stored() && !extras.is_empty(), "{extras:?}");
        }
    }
}
