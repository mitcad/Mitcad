// SPDX-License-Identifier: MIT
//! Sheets with bends ([`MockKernel::bent_sheets`], mitcad#6945): enough of
//! the two sheet operations for a flange At Edge along the whole edge, so
//! that a model test reads the wall's length and width from the sheet's
//! state. The panels are outlines of straight lines.
//!
//! [`MockKernel::bent_sheets`]: super::MockKernel::bent_sheets

use mitcad_model_base::kernel::{BoundingBox, KernelError};
use mitcad_model_base::profile::SegmentGeometry;
use mitcad_model_base::sheet_charts::{
    BoundaryPieceRef, Isometry2, MaterialRegion, RegionMembership, SheetDomainRef, SheetEmbedding,
    SheetGeometry, SheetShapeSpec, SheetSolid, SheetTrimOperation, SheetTrimResult, SheetTrimSpec,
    SourceSpan, TrimDomainResult, TrimEdge, TrimLoop, TrimRegion, TrimSource,
};

use super::MockShape;

/// Two boxes that overlap by less only touch (mm).
const TOUCH: f64 = 1e-6;

/// The corners of the regions' outlines, moved by `map`.
fn corners(regions: &[MaterialRegion], map: Isometry2) -> Result<Vec<[f64; 2]>, KernelError> {
    let mut points = Vec::new();
    for edge in regions.iter().flat_map(|r| &r.loops).flat_map(|l| &l.edges) {
        let SegmentGeometry::Line { start, end } = &edge.curve.geometry else {
            return Err(KernelError::Unsupported(
                "mock bent sheet with curved outline",
            ));
        };
        for t in [edge.curve.range.first, edge.curve.range.last] {
            points.push(map.point([
                start[0] + t * (end[0] - start[0]),
                start[1] + t * (end[1] - start[1]),
            ]));
        }
    }
    Ok(points)
}

/// The least and the greatest coordinates of `points`.
fn extent<const N: usize>(points: &[[f64; N]]) -> [[f64; N]; 2] {
    [
        std::array::from_fn(|i| points.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min)),
        std::array::from_fn(|i| {
            points
                .iter()
                .map(|p| p[i])
                .fold(f64::NEG_INFINITY, f64::max)
        }),
    ]
}

/// The domains of a cut that takes nothing off them, as they are; a cut
/// that may reach the material (by the boxes) is unsupported.
pub(super) fn untouched(spec: &SheetTrimSpec<'_>) -> Result<SheetTrimResult, KernelError> {
    let unsupported = || KernelError::Unsupported("sheet domain trimming");
    if spec.operation != SheetTrimOperation::Difference {
        return Err(unsupported());
    }
    let mut token = 0;
    let mut next = || {
        token += 1;
        token
    };
    let mut domains = Vec::new();
    for domain in spec.domains {
        let [low, high] = extent(&corners(&domain.regions, domain.to_operation)?);
        for tool in spec.tools {
            let [from, to] = extent(&corners(std::slice::from_ref(tool), Isometry2::IDENTITY)?);
            if (0..2).all(|i| high[i].min(to[i]) - low[i].max(from[i]) > TOUCH) {
                return Err(unsupported());
            }
        }
        let mut regions = Vec::new();
        for region in &domain.regions {
            let mut loops = Vec::new();
            for outline in &region.loops {
                let edges = outline
                    .edges
                    .iter()
                    .map(|edge| TrimEdge {
                        token: next(),
                        curve: edge.curve.clone(),
                        lineage: vec![SourceSpan {
                            source: TrimSource::Domain {
                                boundary: BoundaryPieceRef {
                                    domain: domain.domain,
                                    piece: edge.piece.clone(),
                                },
                            },
                            span: edge.curve.range,
                        }],
                    })
                    .collect();
                loops.push(TrimLoop { edges });
            }
            regions.push(TrimRegion {
                token: next(),
                loops,
            });
        }
        domains.push(TrimDomainResult {
            domain: domain.domain,
            regions,
        });
    }
    Ok(SheetTrimResult {
        domains,
        splits: Vec::new(),
        ports: Vec::new(),
        diagnostics: Vec::new(),
    })
}

/// Whether the sheet has a cylindrical bend.
pub(super) fn bent(spec: &SheetShapeSpec<'_>) -> bool {
    spec.patches
        .iter()
        .any(|p| matches!(p.embedding, SheetEmbedding::Cylinder(_)))
}

/// One solid of all the panels and bends; its box is the panels'.
pub(super) fn solid(spec: &SheetShapeSpec<'_>) -> Result<SheetGeometry<MockShape>, KernelError> {
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut faces = Vec::new();
    let mut membership = Vec::new();
    for patch in spec.patches {
        membership.extend((0..patch.regions.len()).map(|region| RegionMembership {
            domain: patch.domain,
            region,
        }));
        match &patch.embedding {
            SheetEmbedding::Plane {
                front_frame,
                front_to_back_sign,
            } => {
                let normal = front_frame.normal();
                for corner in corners(&patch.regions, Isometry2::IDENTITY)? {
                    let front = front_frame.point(corner);
                    let depth = spec.thickness * front_to_back_sign.sign();
                    points.push(front);
                    points.push(std::array::from_fn(|i| front[i] + depth * normal[i]));
                }
            }
            SheetEmbedding::Cylinder(_) => {}
            _ => return Err(KernelError::Unsupported("mock formed sheet")),
        }
        if let SheetDomainRef::Panel(panel) = patch.domain {
            for role in ["sheet_front", "sheet_back"] {
                faces.push(
                    format!("{}:{role}({})", panel.feature, panel.slot)
                        .parse()
                        .expect("sheet face name"),
                );
            }
        }
    }
    let [min, max] = extent(&points);
    Ok(SheetGeometry {
        solids: vec![SheetSolid {
            shape: MockShape {
                history: format!(
                    "bent_sheet({} domains, {min:?}..{max:?})",
                    spec.patches.len()
                ),
                faces,
                edges: Vec::new(),
                bounds: Some(BoundingBox { min, max }),
                parts: Vec::new(),
                prisms: Vec::new(),
            },
            membership,
        }],
        diagnostics: Vec::new(),
    })
}
