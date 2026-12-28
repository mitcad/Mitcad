// SPDX-License-Identifier: MIT
//! What a design shows, in groups that no view can show together
//! (mitcad#7093): an assembly may place a few parts absurdly far from the
//! rest (25 000 km), and a view that frames everything then draws the rest
//! smaller than a pixel.
//!
//! Two groups belong together when a view that frames both draws the larger
//! one at least [`VISIBLE_PIXELS`] tall. What is left apart is therefore too
//! small to see in a view of everything, whichever group one looks for; and
//! where any one thing would be seen in it, everything is one group. The
//! application's Fit frames the largest group ([`fit_box`]) and takes the
//! camera's depth range from the groups (`app/view/FarGroupsView.cpp`); the
//! `.iam` import says which components lie outside it
//! (`mitcad_import::iam_far`).

/// A group drawn smaller than this in a view is too small to see (pixels).
pub const VISIBLE_PIXELS: f64 = 10.0;

/// More groups than this are a scattered design, not one with a few parts
/// far away: it is taken as one group. Bounds the work, too.
const MAX_GROUPS: usize = 1000;

/// The box of one thing shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShownBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// How many bodies it stands for: 1 for a body, 0 for anything else
    /// (a sketch, a plane), which is grouped but does not make its group
    /// the largest.
    pub bodies: u32,
}

/// Things shown near each other.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub bodies: u32,
    /// The indices of its boxes, ascending.
    pub members: Vec<usize>,
}

fn diagonal(min: &[f64; 3], max: &[f64; 3]) -> f64 {
    (0..3)
        .map(|k| (max[k] - min[k]).powi(2))
        .sum::<f64>()
        .sqrt()
}

impl Group {
    fn of(index: usize, shown: &ShownBox) -> Self {
        Self {
            min: shown.min,
            max: shown.max,
            bodies: shown.bodies,
            members: vec![index],
        }
    }

    /// The length of its box's diagonal.
    pub fn diagonal(&self) -> f64 {
        diagonal(&self.min, &self.max)
    }

    /// The distance between its box and another (0 where they meet).
    pub fn gap(&self, min: &[f64; 3], max: &[f64; 3]) -> f64 {
        (0..3)
            .map(|k| (min[k] - self.max[k]).max(self.min[k] - max[k]).max(0.0))
            .map(|d| d * d)
            .sum::<f64>()
            .sqrt()
    }

    fn join(&mut self, mut other: Group) {
        for k in 0..3 {
            self.min[k] = self.min[k].min(other.min[k]);
            self.max[k] = self.max[k].max(other.max[k]);
        }
        self.bodies += other.bodies;
        // The shorter list onto the longer one.
        if other.members.len() > self.members.len() {
            std::mem::swap(&mut self.members, &mut other.members);
        }
        self.members.extend(other.members);
    }
}

/// The boxes in groups for a view `view_pixels` pixels along its longer
/// side, the largest group first: the one of the most bodies, of equals the
/// one with the larger box, then the one whose first box comes first. Boxes
/// that are not finite are in no group.
///
/// The groups do not depend on the order of the boxes: joining two only
/// brings a third nearer.
pub fn groups(boxes: &[ShownBox], view_pixels: f64) -> Vec<Group> {
    let reach = (view_pixels / VISIBLE_PIXELS).max(1.0);
    let mut order: Vec<(f64, usize)> = boxes
        .iter()
        .enumerate()
        .filter(|(_, b)| b.min.iter().chain(&b.max).all(|v| v.is_finite()))
        .map(|(i, b)| (diagonal(&b.min, &b.max), i))
        .collect();
    // The large ones first: most of the others then join them at once.
    order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut found: Vec<Group> = Vec::new();
    for &(_, i) in &order {
        let mut joined = Group::of(i, &boxes[i]);
        // Again after each: the joined one reaches farther.
        while let Some(near) = found.iter().position(|g| {
            g.gap(&joined.min, &joined.max) <= reach * g.diagonal().max(joined.diagonal())
        }) {
            joined.join(found.swap_remove(near));
        }
        found.push(joined);
        if found.len() > MAX_GROUPS {
            return whole(boxes, &order).into_iter().collect();
        }
    }
    for group in &mut found {
        group.members.sort_unstable();
    }
    found.sort_by(|a, b| {
        b.bodies
            .cmp(&a.bodies)
            .then(b.diagonal().total_cmp(&a.diagonal()))
            .then(a.members.cmp(&b.members))
    });
    found
}

/// Every box of `order` as one group.
fn whole(boxes: &[ShownBox], order: &[(f64, usize)]) -> Option<Group> {
    let mut all = order.iter().map(|&(_, i)| Group::of(i, &boxes[i]));
    let mut group = all.next()?;
    for other in all {
        group.join(other);
    }
    group.members.sort_unstable();
    Some(group)
}

/// The box a fit frames in place of everything shown, for a view
/// `view_pixels` pixels along its longer side: the largest group's, where a
/// view of everything would draw it too small to see. None: everything is
/// framed.
pub fn fit_box(boxes: &[ShownBox], view_pixels: f64) -> Option<([f64; 3], [f64; 3])> {
    match groups(boxes, view_pixels).as_slice() {
        [largest, _, ..] => Some((largest.min, largest.max)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: f64 = 1000.0;
    /// As far as the reported assembly's parts (mm).
    const FAR: f64 = 2.6e10;

    /// A body: a cube of `size` with its corner at `at`.
    fn cube(at: [f64; 3], size: f64) -> ShownBox {
        ShownBox {
            min: at,
            max: at.map(|v| v + size),
            bodies: 1,
        }
    }

    /// A machine: 5 x 5 x 4 bodies of 100 mm, 500 mm apart.
    fn machine() -> Vec<ShownBox> {
        (0..100)
            .map(|i| {
                let at = [i % 5, (i / 5) % 5, i / 25].map(|n| 500.0 * f64::from(n));
                cube(at, 100.0)
            })
            .collect()
    }

    const MACHINE: ([f64; 3], [f64; 3]) = ([0.0; 3], [2100.0, 2100.0, 1600.0]);

    #[test]
    fn one_cluster_is_framed_whole() {
        assert_eq!(fit_box(&machine(), VIEW), None);
        assert_eq!(groups(&machine(), VIEW).len(), 1);
    }

    #[test]
    fn an_empty_design_and_a_single_far_body_are_framed_whole() {
        assert_eq!(fit_box(&[], VIEW), None);
        assert!(groups(&[], VIEW).is_empty());
        // Alone, however far from the origin.
        assert_eq!(fit_box(&[cube([FAR, FAR, 0.0], 10.0)], VIEW), None);
    }

    #[test]
    fn one_far_body_is_left_out() {
        let mut boxes = machine();
        boxes.insert(3, cube([FAR, 0.0, 0.0], 100.0));
        assert_eq!(fit_box(&boxes, VIEW), Some(MACHINE));
        let found = groups(&boxes, VIEW);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].bodies, 100);
        assert_eq!(found[1].members, [3]);
        // One near, one far: the larger one.
        let two = [cube([FAR, 0.0, 0.0], 10.0), cube([0.0; 3], 20.0)];
        assert_eq!(fit_box(&two, VIEW), Some(([0.0; 3], [20.0; 3])));
    }

    #[test]
    fn ten_far_bodies_near_each_other_are_one_group_left_out() {
        let mut boxes = machine();
        // Larger than the machine, but fewer.
        boxes.extend((0..10).map(|i| cube([FAR + 3000.0 * f64::from(i), 0.0, 0.0], 2000.0)));
        assert_eq!(fit_box(&boxes, VIEW), Some(MACHINE));
        let found = groups(&boxes, VIEW);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].members, (100..110).collect::<Vec<_>>());
    }

    #[test]
    fn two_groups_that_both_show_are_framed_whole() {
        // 100 m apart: the machine is some 3.4 m across, 30 pixels.
        let mut boxes = machine();
        boxes.push(cube([100_000.0, 0.0, 0.0], 100.0));
        assert_eq!(fit_box(&boxes, VIEW), None);
        // Whatever is seen in a view of everything, all of it is framed.
        for distance in [1e3, 1e4, 1e5, 2e5, 3e5] {
            let last = boxes.len() - 1;
            boxes[last] = cube([distance, 0.0, 0.0], 100.0);
            let (min, max) = ([0.0; 3], [distance + 100.0, 2100.0, 1600.0]);
            let seen = VIEW * diagonal(&MACHINE.0, &MACHINE.1) / diagonal(&min, &max);
            assert!(seen >= VISIBLE_PIXELS, "{distance}: {seen}");
            assert_eq!(fit_box(&boxes, VIEW), None, "{distance}");
        }
    }

    #[test]
    fn what_is_left_out_leaves_every_group_too_small_to_see() {
        let mut boxes = machine();
        boxes.push(cube([5e5, 0.0, 0.0], 100.0));
        let found = groups(&boxes, VIEW);
        assert_eq!(found.len(), 2);
        let all = diagonal(&[0.0; 3], &[5e5 + 100.0, 2100.0, 1600.0]);
        for group in &found {
            assert!(VIEW * group.diagonal() / all < VISIBLE_PIXELS);
        }
    }

    #[test]
    fn something_large_that_is_no_body_keeps_everything() {
        // Two small bodies at the ends of a sketch 100 m long.
        let mut boxes = vec![cube([0.0; 3], 10.0), cube([1e5, 0.0, 0.0], 10.0)];
        assert!(fit_box(&boxes, VIEW).is_some());
        boxes.push(ShownBox {
            min: [0.0; 3],
            max: [1e5, 5e4, 0.0],
            bodies: 0,
        });
        assert_eq!(fit_box(&boxes, VIEW), None);
        // What is no body does not outnumber the bodies.
        let mut origin: Vec<ShownBox> = (0..7)
            .map(|_| ShownBox {
                bodies: 0,
                ..cube([0.0; 3], 10.0)
            })
            .collect();
        origin.push(cube([FAR, 0.0, 0.0], 10.0));
        let framed = fit_box(&origin, VIEW).expect("the body is framed");
        assert_eq!(framed.0, [FAR, 0.0, 0.0]);
    }

    #[test]
    fn the_order_of_the_boxes_does_not_matter() {
        let mut boxes = machine();
        boxes.extend((0..10).map(|i| cube([FAR, 900.0 * f64::from(i), 0.0], 50.0)));
        let forward = fit_box(&boxes, VIEW);
        boxes.reverse();
        assert_eq!(fit_box(&boxes, VIEW), forward);
        assert_eq!(forward, Some(MACHINE));
    }

    #[test]
    fn a_scattered_design_and_boxes_that_are_not_finite() {
        // More single points than groups are told apart: one group.
        let scattered: Vec<ShownBox> = (0..1100)
            .map(|i| cube([1e6 * f64::from(i), 0.0, 0.0], 1.0))
            .collect();
        let found = groups(&scattered, VIEW);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].members.len(), 1100);
        let mut boxes = machine();
        boxes.push(cube([f64::NAN, 0.0, 0.0], 1.0));
        boxes.push(cube([f64::INFINITY, 0.0, 0.0], 1.0));
        assert_eq!(fit_box(&boxes, VIEW), None);
    }
}
