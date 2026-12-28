// SPDX-License-Identifier: MIT
//! What the view shows, in groups that no view can show together
//! (mitcad#7093, `mitcad_model::far_groups`; the C++ side is
//! `app/view/FarGroupsView.cpp`).

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    extern "Rust" {
        /// The groups of the boxes `boxes` (six numbers each: the least x,
        /// y and z, then the greatest) for a view `view_pixels` pixels along
        /// its longer side, the one Fit frames first: each group's box, six
        /// numbers likewise. `bodies` says for each box how many bodies it
        /// stands for (0 for what is no body).
        fn shown_groups(boxes: &[f64], bodies: &[u32], view_pixels: f64) -> Vec<f64>;
    }
}

fn shown_groups(boxes: &[f64], bodies: &[u32], view_pixels: f64) -> Vec<f64> {
    use mitcad_model::far_groups::{ShownBox, groups};
    // Whole boxes only; an incomplete one at the end is left out.
    let (boxes, _) = boxes.as_chunks::<6>();
    let shown: Vec<ShownBox> = boxes
        .iter()
        .zip(bodies)
        .map(|(&[x0, y0, z0, x1, y1, z1], &bodies)| ShownBox {
            min: [x0, y0, z0],
            max: [x1, y1, z1],
            bodies,
        })
        .collect();
    groups(&shown, view_pixels)
        .iter()
        .flat_map(|group| group.min.into_iter().chain(group.max))
        .collect()
}
