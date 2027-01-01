// SPDX-License-Identifier: MIT
//! Board feet, the default grain and edge banding (`wood_list.rs`).

use mitcad_model_build::{
    BOARD_FEET_PER_CUBIC_METRE, EDGE_BANDING_EDGES, EdgeBanding, Grain, grain_of,
};

#[test]
fn a_board_foot_is_144_cubic_inches() {
    // 1 m³ is about 423.776 board feet.
    assert!((BOARD_FEET_PER_CUBIC_METRE - 423.776).abs() < 1e-3);
}

#[test]
fn the_grain_runs_along_the_longer_side_unless_set() {
    assert_eq!(grain_of(None, 800.0, 300.0), (Grain::Width, false));
    assert_eq!(grain_of(None, 300.0, 800.0), (Grain::Height, false));
    assert_eq!(grain_of(None, 300.0, 300.0), (Grain::Width, false));
    assert_eq!(
        grain_of(Some("height"), 800.0, 300.0),
        (Grain::Height, true)
    );
    assert_eq!(
        grain_of(Some("sideways"), 800.0, 300.0),
        (Grain::Width, false)
    );
}

/// A shelf 800 wide and 300 high banded 2 mm on its front edge (along
/// its width) and both ends (along its height): cut 796 x 298 before
/// banding, 800 + 2 x 300 = 1400 mm of band.
#[test]
fn edge_banding_gives_the_size_to_cut_and_the_bands_length() {
    let banding = EdgeBanding {
        edges: vec!["width_1".into(), "height_1".into(), "height_2".into()],
        thickness: 2.0,
    };
    assert_eq!(banding.counts(), (1, 2));
    assert_eq!(banding.cut_size(800.0, 300.0), (796.0, 298.0));
    assert_eq!(banding.length(800.0, 300.0), 1400.0);
    let all = EdgeBanding {
        edges: EDGE_BANDING_EDGES.map(str::to_owned).to_vec(),
        thickness: 1.0,
    };
    assert_eq!(all.cut_size(800.0, 300.0), (798.0, 298.0));
    assert_eq!(all.length(800.0, 300.0), 2200.0);
}
