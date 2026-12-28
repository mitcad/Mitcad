// SPDX-License-Identifier: MIT
//! A 3-axis operation's boundary, the tool kept inside it, on it or let
//! outside it (Tool Containment). The operations keep the tool's center
//! within a region ([`Region`]); [`contained`] gives that region for the
//! boundary picked: the boundary itself for the center on it, moved in by
//! the tool's radius for the whole tool inside, out by it for the whole
//! tool past it, and by the additional offset more.

use serde::{Deserialize, Serialize};

use crate::CamError;
use crate::geom::Region;
use crate::ops::path::seg_distance;
use crate::ops::pocket::{region_shape, shape_offset};
use crate::ops::roughing::regions_of;

/// Where the tool goes at the boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Containment {
    /// The whole tool stays inside the boundary.
    Inside,
    /// The tool's center goes up to the boundary.
    #[default]
    Center,
    /// The tool goes past the boundary by its radius.
    Outside,
}

impl Containment {
    /// How far outside the boundary a tool of `radius` has its center (mm,
    /// below 0: inside it), `more` the additional offset: outward, but for
    /// a tool kept inside, which it takes farther in.
    pub fn reach(self, radius: f64, more: f64) -> f64 {
        match self {
            Containment::Inside => -radius - more,
            Containment::Center => more,
            Containment::Outside => radius + more,
        }
    }
}

/// How much nearer to the boundary than asked an offset outline may come
/// (mm).
const NEARER: f64 = 0.01;

/// Said when the offset of a boundary comes out wrong.
const CROSSES: &str = "The boundary cannot be offset by this much without crossing itself: pick another boundary, or set the Tool Containment to Tool Center on Boundary.";

/// The regions the tool's center stays within for the boundary `region`
/// moved outward by `reach` (inward below 0); none where nothing is left
/// of it. A boundary not moved is given as it is.
pub fn contained(region: &Region, reach: f64) -> Result<Vec<Region>, CamError> {
    region.validate().map_err(CamError::new)?;
    if reach == 0.0 {
        return Ok(vec![region.clone()]);
    }
    let regions = regions_of(&shape_offset(&region_shape(region), -reach));
    // Every outline as far from the picked ones as asked, at its corners
    // and between them.
    let picked: Vec<_> = std::iter::once(&region.outer)
        .chain(&region.islands)
        .flat_map(|c| c.segments())
        .collect();
    let far = |p: [f64; 2]| {
        picked
            .iter()
            .all(|s| seg_distance(s, p) >= reach.abs() - NEARER)
    };
    let holds = regions
        .iter()
        .flat_map(|r| std::iter::once(&r.outer).chain(&r.islands))
        .flat_map(|c| c.segments())
        .all(|s| {
            let middle = [(s.start[0] + s.end[0]) / 2.0, (s.start[1] + s.end[1]) / 2.0];
            far(s.start) && (s.arc.is_some() || far(middle))
        });
    if holds {
        Ok(regions)
    } else {
        Err(CamError::new(CROSSES))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Contour;

    fn area(regions: &[Region]) -> f64 {
        regions
            .iter()
            .map(|r| r.outer.area().abs() - r.islands.iter().map(|i| i.area().abs()).sum::<f64>())
            .sum()
    }

    #[test]
    fn the_tool_inside_on_and_outside_a_boundary() {
        assert_eq!(Containment::Inside.reach(3.0, 0.5), -3.5);
        assert_eq!(Containment::Center.reach(3.0, 0.5), 0.5);
        assert_eq!(Containment::Outside.reach(3.0, 0.5), 3.5);
        let square = Region::new(Contour::rectangle([0.0, 0.0], [20.0, 20.0]), Vec::new());
        assert_eq!(contained(&square, 0.0).unwrap(), vec![square.clone()]);
        assert!((area(&contained(&square, -3.0).unwrap()) - 14.0 * 14.0).abs() < 1e-6);
        // Outward the corners are rounded: the square, its sides and four
        // quarter circles.
        let round = 400.0 + 4.0 * 60.0 + std::f64::consts::PI * 9.0;
        assert!((area(&contained(&square, 3.0).unwrap()) - round).abs() < 1e-3);
        // A tool wider than the boundary has no place in it.
        assert!(contained(&square, -11.0).unwrap().is_empty());
    }

    #[test]
    fn an_island_grows_as_the_boundary_shrinks() {
        let ring = Region::new(
            Contour::rectangle([-20.0, -20.0], [20.0, 20.0]),
            vec![Contour::circle([0.0, 0.0], 8.0)],
        );
        let pi = std::f64::consts::PI;
        let inside = contained(&ring, -2.0).unwrap();
        assert_eq!(inside.len(), 1);
        assert_eq!(inside[0].islands.len(), 1);
        assert!((area(&inside) - (36.0 * 36.0 - pi * 100.0)).abs() < 1e-3);
        let outside = contained(&ring, 2.0).unwrap();
        assert!((outside[0].islands[0].area().abs() - pi * 36.0).abs() < 1e-3);
    }

    /// An outline of short straight pieces, as an edge along a free-form
    /// wall gives, with a waist narrower than the tool: two places.
    #[test]
    fn a_waisted_outline_parts_in_two() {
        let points: Vec<[f64; 2]> = (0..720)
            .map(|k| {
                let t = f64::from(k).to_radians() / 2.0;
                let r = 20.0 + 14.0 * (2.0 * t).cos();
                [r * t.cos(), r * t.sin()]
            })
            .collect();
        let region = Region::new(Contour::polygon(&points), Vec::new());
        assert_eq!(contained(&region, -5.0).unwrap().len(), 1);
        assert_eq!(contained(&region, -7.0).unwrap().len(), 2);
        assert_eq!(contained(&region, 7.0).unwrap().len(), 1);
    }
}
