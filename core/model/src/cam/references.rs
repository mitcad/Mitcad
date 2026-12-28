// SPDX-License-Identifier: MIT
//! The geometry the design's CAM refers to, each with the occurrence it was
//! picked at (mitcad#6507): the bodies, fixtures, stock body, work axes and
//! toolpath patterns' directions and axes of the setups, the inputs of
//! their operations, and the parts, copies and offcuts of the nests. A new
//! input that names a body, a sketch or an occurrence is added here, and
//! Make Unique and the moves follow it ([`crate::placed_references`]).

use super::nest::{CamNest, NestStock};
use super::uses::CamUse;
use super::{
    CamBody, CamInput, CamOperation, CamPattern, CamSetup, CamState, OperationKind, Stock, Wcs,
    WcsOrigin,
};
use crate::features::geom_ref::GeomRef;
use crate::placed_references::PlacedReference;

impl CamState {
    pub(crate) fn placed_references_mut(&mut self) -> Vec<PlacedReference<'_>> {
        let mut out = Vec::new();
        for setup in &mut self.setups {
            out.extend(setup.placed_references_mut());
        }
        for nest in &mut self.nests {
            out.extend(nest.placed_references_mut());
        }
        out
    }
}

impl CamSetup {
    pub(crate) fn placed_references_mut(&mut self) -> Vec<PlacedReference<'_>> {
        let mut out: Vec<PlacedReference<'_>> = setup_references(
            &mut self.bodies,
            &mut self.fixtures,
            &mut self.stock,
            &mut self.wcs,
            &mut self.patterns,
        )
        .into_iter()
        .map(|(_, reference)| reference)
        .collect();
        for operation in &mut self.operations {
            add_operation(operation, &mut out);
        }
        out
    }
}

/// What a setup itself refers to, without its operations, each with what it
/// is to the setup.
pub(super) fn setup_references<'a>(
    bodies: &'a mut [CamBody],
    fixtures: &'a mut [CamBody],
    stock: &'a mut Stock,
    wcs: &'a mut Wcs,
    patterns: &'a mut [CamPattern],
) -> Vec<(CamUse, PlacedReference<'a>)> {
    let body = |b: &'a mut CamBody| PlacedReference::body(&mut b.body, None, &mut b.occurrence);
    let machined = bodies.iter_mut().map(|b| (CamUse::Machined, body(b)));
    let mut out: Vec<_> = machined
        .chain(fixtures.iter_mut().map(|b| (CamUse::Fixture, body(b))))
        .collect();
    if let Stock::Body { body, occurrence } = stock {
        let reference = PlacedReference::body(body, None, occurrence);
        out.push((CamUse::Stock, reference));
    }
    let axes = wcs.placed_references_mut();
    out.extend(axes.into_iter().map(|r| (CamUse::WorkZero, r)));
    for pattern in patterns {
        let picks = pattern.kind.placed_references_mut();
        out.extend(picks.into_iter().map(|r| (CamUse::ToolpathPattern, r)));
    }
    out
}

impl Wcs {
    /// The work zero's point and the axes X, Y and Z, those that are picked.
    pub(crate) fn placed_references_mut(&mut self) -> Vec<PlacedReference<'_>> {
        let mut out = Vec::new();
        if let WcsOrigin::Point { at, occurrence } = &mut self.origin {
            out.push(PlacedReference::geometry(at, occurrence));
        }
        for (axis, occurrence) in [
            (&mut self.x, &mut self.x_occurrence),
            (&mut self.y, &mut self.y_occurrence),
            (&mut self.z, &mut self.z_occurrence),
        ] {
            if let Some(axis) = axis {
                out.push(PlacedReference::geometry(axis, occurrence));
            }
        }
        out
    }
}

impl CamOperation {
    /// All it takes from the design by picks: its inputs, its entry,
    /// predrill and tab positions and a round finishing's center.
    pub(crate) fn inputs_mut(&mut self) -> impl Iterator<Item = &mut CamInput> {
        picked(self).1
    }

    /// The single points it takes (mitcad#6681): holes, positions, centers
    /// and where a typed text is. Not what is read as an outline: a curve a
    /// typed text runs along, and a sketch's circle whose diameter is the
    /// bore's or the thread's.
    pub(crate) fn points_mut(&mut self) -> Vec<PlacedReference<'_>> {
        let round = matches!(
            self.kind,
            OperationKind::HelicalBore { .. } | OperationKind::ThreadMill { .. }
        );
        self.inputs_mut()
            .filter(|input| match input {
                CamInput::Point { at, .. } => {
                    !(round && matches!(at, GeomRef::SketchCurves { .. }))
                }
                CamInput::Text { at, .. } => !matches!(at, GeomRef::SketchCurves { .. }),
                _ => false,
            })
            .filter_map(input_reference)
            .collect()
    }
}

/// The Router Edge an operation mills, and its picks.
fn picked(
    operation: &mut CamOperation,
) -> (
    Option<PlacedReference<'_>>,
    impl Iterator<Item = &mut CamInput>,
) {
    let (mut edge, mut center) = (None, None);
    match &mut operation.kind {
        OperationKind::RouterEdge {
            feature,
            occurrence,
        } => edge = Some(PlacedReference::feature(feature, None, occurrence)),
        OperationKind::RoundFinish { center: point, .. } => center = point.as_mut(),
        _ => {}
    }
    let tabs = operation
        .tabs
        .iter_mut()
        .filter_map(|tabs| tabs.positions.as_mut())
        .flatten();
    let inputs = operation
        .inputs
        .iter_mut()
        .chain(&mut operation.entry_positions)
        .chain(&mut operation.predrill_positions)
        .chain(tabs)
        .chain(center);
    (edge, inputs)
}

pub(super) fn add_operation<'a>(
    operation: &'a mut CamOperation,
    out: &mut Vec<PlacedReference<'a>>,
) {
    let (edge, inputs) = picked(operation);
    out.extend(edge);
    out.extend(inputs.filter_map(input_reference));
}

/// What an input names; none for the stock.
fn input_reference(input: &mut CamInput) -> Option<PlacedReference<'_>> {
    Some(match input {
        CamInput::Stock => return None,
        CamInput::Face {
            body,
            face,
            occurrence,
        }
        | CamInput::Avoid {
            body,
            face,
            occurrence,
        } => PlacedReference::body(body, Some(face), occurrence),
        CamInput::Edges {
            body,
            edges,
            occurrence,
        } => PlacedReference::edges(body, edges, occurrence),
        CamInput::Body { body, occurrence } => PlacedReference::body(body, None, occurrence),
        CamInput::Region {
            sketch,
            region,
            occurrence,
        } => PlacedReference::feature(sketch, Some(region), occurrence),
        // (Curves are numbered in their sketch.)
        CamInput::Curves {
            sketch, occurrence, ..
        }
        | CamInput::Sketch { sketch, occurrence } => {
            PlacedReference::feature(sketch, None, occurrence)
        }
        CamInput::Point {
            at,
            occurrence,
            copies_of,
        }
        | CamInput::Text {
            at,
            occurrence,
            copies_of,
            ..
        } => PlacedReference::point(at, copies_of, occurrence),
    })
}

impl CamNest {
    pub(crate) fn placed_references_mut(&mut self) -> Vec<PlacedReference<'_>> {
        let mut out: Vec<PlacedReference<'_>> = self
            .parts
            .iter_mut()
            .map(|p| PlacedReference::body(&mut p.body, p.face.as_mut(), &mut p.occurrence))
            .collect();
        for stock in &mut self.stocks {
            if let NestStock::Offcut { sketch, region, .. } = stock {
                out.push(PlacedReference::region(sketch, region));
            }
        }
        out.extend(
            self.layout
                .copies
                .iter_mut()
                .map(|c| PlacedReference::body(&mut c.body, Some(&mut c.face), &mut c.occurrence)),
        );
        out
    }
}
