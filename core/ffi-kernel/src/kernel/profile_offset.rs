// SPDX-License-Identifier: MIT
//! Profile offsets: sketch regions offset in their plane for a solid
//! Extrude or Revolve (mitcad#3211;
//! `geometry/include/mitcad/geometry/profile_offset.hpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// A segment of an offset loop; its name is the index of the source
    /// segment it comes from, among the source regions' segments in order.
    #[derive(Clone, Debug)]
    struct OffsetSegment {
        geometry: Segment,
    }

    #[derive(Clone, Debug)]
    struct OffsetLoop {
        segments: Vec<OffsetSegment>,
    }

    /// An offset region: the outer loop first, then the holes.
    #[derive(Clone, Debug)]
    struct OffsetRegion {
        loops: Vec<OffsetLoop>,
    }

    unsafe extern "C++" {
        include!("bridge/profile_offset.hpp");
        include!("bridge/trycatch.hpp");

        type Frame = crate::kernel::profile::ffi::Frame;
        type Region = crate::kernel::profile::ffi::Region;
        type Segment = crate::kernel::profile::ffi::Segment;

        /// geometry::offset_regions: each region offset in the frame's
        /// plane by `distance` (positive grows it), its segments named as
        /// the source segments they come from.
        fn offset_profile_regions(
            frame: &Frame,
            regions: &[Region],
            distance: f64,
        ) -> Result<Vec<OffsetRegion>>;
    }
}

use mitcad_model::{
    KernelError, ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SegmentKey,
    SketchFrame,
};

use super::profile;

/// The regions offset by `distance` in their sketch plane, each segment
/// keyed as the source segment it comes from; a second piece of one source
/// segment in a region gets the next free occurrence number, so that the
/// region's keys stay apart.
pub fn offset_regions(
    frame: &SketchFrame,
    regions: &[ProfileRegion],
    distance: f64,
) -> Result<Vec<ProfileRegion>, KernelError> {
    // The source segments in order; each passed named by its index.
    let mut sources: Vec<&SegmentKey> = Vec::new();
    let mut input = Vec::with_capacity(regions.len());
    for region in regions {
        let mut loops = Vec::with_capacity(region.loops.len());
        for source_loop in &region.loops {
            let mut segments = Vec::with_capacity(source_loop.segments.len());
            for segment in &source_loop.segments {
                segments.push(profile::segment(
                    sources.len().to_string(),
                    &segment.geometry,
                ));
                sources.push(&segment.key);
            }
            loops.push(profile::ffi::Loop { segments });
        }
        input.push(profile::ffi::Region {
            name: region.key.to_string(),
            loops,
        });
    }
    let output = ffi::offset_profile_regions(&profile::frame(frame), &input, distance)
        .map_err(super::failed)?;
    if output.len() != regions.len() {
        return Err(KernelError::failed(
            "the profile offset returned another number of regions",
        ));
    }
    let mut result = Vec::with_capacity(regions.len());
    for (region, offset) in regions.iter().zip(output) {
        let mut used: Vec<SegmentKey> = region
            .loops
            .iter()
            .flat_map(|l| l.segments.iter().map(|s| s.key.clone()))
            .collect();
        let mut taken: Vec<SegmentKey> = Vec::new();
        let mut loops = Vec::with_capacity(offset.loops.len());
        for offset_loop in offset.loops {
            let mut segments = Vec::with_capacity(offset_loop.segments.len());
            for segment in offset_loop.segments {
                let index: usize = segment.geometry.name.parse().map_err(|_| {
                    KernelError::failed("the profile offset lost a segment's source")
                })?;
                let source = sources.get(index).ok_or_else(|| {
                    KernelError::failed("the profile offset lost a segment's source")
                })?;
                let mut key = (*source).clone();
                if taken.contains(&key) {
                    // Another piece of the same source segment.
                    let mut n = key.occurrence.unwrap_or(0) + 1;
                    loop {
                        let candidate = SegmentKey {
                            occurrence: Some(n),
                            ..key.clone()
                        };
                        if !used.contains(&candidate) && !taken.contains(&candidate) {
                            key = candidate;
                            break;
                        }
                        n += 1;
                    }
                    used.push(key.clone());
                }
                taken.push(key.clone());
                segments.push(ProfileSegment {
                    key,
                    geometry: geometry_of(segment.geometry)?,
                });
            }
            loops.push(ProfileLoop { segments });
        }
        result.push(ProfileRegion {
            key: region.key.clone(),
            loops,
        });
    }
    Ok(result)
}

fn geometry_of(s: profile::ffi::Segment) -> Result<SegmentGeometry, KernelError> {
    use profile::ffi::SegmentKind as K;
    Ok(match s.kind {
        K::Line => SegmentGeometry::Line {
            start: s.start,
            end: s.end,
        },
        K::Arc => SegmentGeometry::Arc {
            center: s.center,
            radius: s.radius,
            start_angle: s.start_angle,
            end_angle: s.end_angle,
        },
        K::Circle => SegmentGeometry::Circle {
            center: s.center,
            radius: s.radius,
            start: s.rotation,
        },
        K::Ellipse => SegmentGeometry::Ellipse {
            center: s.center,
            major_radius: s.radius,
            minor_radius: s.minor_radius,
            rotation: s.rotation,
        },
        K::EllipseArc => SegmentGeometry::EllipseArc {
            center: s.center,
            major_radius: s.radius,
            minor_radius: s.minor_radius,
            rotation: s.rotation,
            start_angle: s.start_angle,
            end_angle: s.end_angle,
        },
        K::BSpline => {
            if !s.poles.len().is_multiple_of(2) {
                return Err(KernelError::failed(
                    "the profile offset returned an incomplete spline pole",
                ));
            }
            SegmentGeometry::BSpline {
                degree: s.degree,
                poles: s.poles.as_chunks::<2>().0.to_vec(),
                weights: s.weights,
                knots: s.knots,
                multiplicities: s.multiplicities,
                periodic: s.periodic,
            }
        }
        _ => {
            return Err(KernelError::failed(
                "the profile offset returned an unsupported curve",
            ));
        }
    })
}
