// SPDX-License-Identifier: MIT
//! Bodies absurdly far apart in `model_render`'s pictures (mitcad#7853): an
//! assembly may place a few parts 26 000 km from the rest, and a picture of
//! everything then draws the rest smaller than a pixel. The groups are the
//! application's ([`crate::far_groups`], mitcad#7093): a picture that frames
//! "all" bodies frames the largest one, as Fit does, and an orthographic
//! one takes its depths from the group its camera looks at.

use mitcad_preview::{Aabb, Camera};
use mitcad_vec3::{norm, sub};

use crate::far_groups::{Group, ShownBox, groups};

/// How far bodies whose depths a picture tells apart may reach (mm), as for
/// the ray-traced picture (`kRenderedReach`, `app/view/FarGroups.hpp`): the
/// depths are in single precision, whose steps are 0.06 mm there.
const REACH: f64 = 1.0e6;

/// The placements drawn, by their boxes, in groups.
pub(super) struct FarGroups {
    /// The box of all.
    whole: Option<Aabb>,
    /// The largest first; the members are placements. Empty with one group.
    groups: Vec<Group>,
    /// How many placements there are.
    count: usize,
}

fn box_of(group: &Group) -> Aabb {
    Aabb {
        min: group.min,
        max: group.max,
    }
}

impl FarGroups {
    /// `boxes`: each placement's, None for one without; for a picture of
    /// `size` pixels.
    pub(super) fn new(boxes: Vec<Option<Aabb>>, size: [u32; 2]) -> Self {
        let (owners, shown): (Vec<usize>, Vec<ShownBox>) = boxes
            .iter()
            .enumerate()
            .filter_map(|(at, b)| {
                b.map(|b| {
                    let shown = ShownBox {
                        min: b.min,
                        max: b.max,
                        bodies: 1,
                    };
                    (at, shown)
                })
            })
            .unzip();
        let mut found = groups(&shown, f64::from(size[0].max(size[1])));
        if found.len() < 2 {
            found.clear();
        }
        for group in &mut found {
            for member in &mut group.members {
                *member = owners[*member];
            }
        }
        Self {
            whole: boxes.iter().flatten().copied().reduce(Aabb::union),
            groups: found,
            count: boxes.len(),
        }
    }

    /// The box a picture of all bodies frames: the largest group's.
    pub(super) fn framed(&self) -> Option<Aabb> {
        self.groups.first().map(box_of).or(self.whole)
    }

    /// Which placements lie absurdly far from what `camera` looks at: those
    /// outside the group nearest its target, but for others that reach no
    /// farther than [`REACH`] with it. Empty where there are none.
    pub(super) fn apart(&self, camera: &Camera) -> Vec<bool> {
        let gap = |group: &Group| group.gap(&camera.target, &camera.target);
        let Some(looked) = self.groups.iter().min_by(|a, b| gap(a).total_cmp(&gap(b))) else {
            return Vec::new();
        };
        let mut near = box_of(looked);
        let mut apart = vec![false; self.count];
        for group in &self.groups {
            let both = near.union(box_of(group));
            if group.members == looked.members || norm(sub(both.max, both.min)) <= REACH {
                near = both;
            } else {
                for &member in &group.members {
                    apart[member] = true;
                }
            }
        }
        if apart.contains(&true) {
            apart
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use mitcad_preview::{Frame, Projection, View, resolve_camera};

    use super::*;

    fn cube(at: [f64; 3]) -> Aabb {
        Aabb {
            min: at,
            max: at.map(|v| v + 10.0),
        }
    }

    fn camera_on(bounds: Aabb) -> Camera {
        let frame = Frame {
            bounds: Some(bounds),
            explicit: true,
        };
        let view = View::Named("iso".into());
        resolve_camera(&view, Some(Projection::Orthographic), frame, 1.0, &[])
            .expect("a camera")
            .0
    }

    /// Two near bodies and one 26 000 km away, a placement without a box
    /// between them: "all" frames the near ones, and what lies apart goes by
    /// what the camera looks at.
    #[test]
    fn all_bodies_are_those_of_the_largest_group() {
        let far = cube([2.6e10, 0.0, 0.0]);
        let boxes = vec![
            Some(far),
            None,
            Some(cube([0.0; 3])),
            Some(cube([0.0, 30.0, 0.0])),
        ];
        let groups = FarGroups::new(boxes, [200, 100]);
        let near = Aabb {
            min: [0.0; 3],
            max: [10.0, 40.0, 10.0],
        };
        assert_eq!(groups.framed(), Some(near));
        assert_eq!(groups.apart(&camera_on(near)), [true, false, false, false]);
        assert_eq!(groups.apart(&camera_on(far)), [false, false, true, true]);

        // One group: everything, and nothing apart.
        let boxes = vec![Some(cube([0.0; 3])), Some(cube([0.0, 30.0, 0.0]))];
        let groups = FarGroups::new(boxes, [200, 100]);
        assert_eq!(groups.framed(), Some(near));
        assert!(groups.apart(&camera_on(near)).is_empty());
    }
}
