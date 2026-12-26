// SPDX-License-Identifier: MIT
//! A Cancel is asked for within each operation, also by the threads it
//! starts, and stops it with its own words.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::geom::{Contour, Region};
use crate::ops::adaptive::Adaptive;
use crate::ops::entry::Entry;
use crate::ops::pocket::PocketOp;
use crate::ops::raster::tests::{ball, cutting, hemisphere};
use crate::ops::surface::Surface;
use crate::ops::{Depths, Direction, Heights, RasterOp, WaterlineOp, pocket, raster, waterline};
use crate::tool::Tool;
use crate::toolpath::Toolpath;

/// `plan` stopped at its `after`th question: what it gave, and how often it
/// asked.
fn stopped<R>(after: usize, plan: impl Fn() -> R) -> (R, usize) {
    let count = Arc::new(AtomicUsize::new(0));
    let asked = Arc::clone(&count);
    let _stop = stop_when(Some(Arc::new(move || {
        asked.fetch_add(1, Ordering::Relaxed) + 1 >= after
    })));
    (plan(), count.load(Ordering::Relaxed))
}

/// Refused in the words of a Cancel at the third question, and at the first
/// where it asks no third.
fn stops(name: &str, plan: &dyn Fn() -> Result<Toolpath, CamError>) {
    assert!(plan().is_ok(), "{name}: {:?}", plan().err());
    let (_, asks) = stopped(usize::MAX, plan);
    assert!(asks >= 3, "{name} asks {asks} times");
    let (made, _) = stopped(3, plan);
    assert_eq!(made.unwrap_err().message, STOPPED, "{name}");
    // Nobody asks any more.
    assert!(!asked() && asking().is_none());
}

fn square(adaptive: Option<Adaptive>) -> PocketOp {
    PocketOp {
        region: Region::new(Contour::rectangle([0.0, 0.0], [30.0, 25.0]), vec![]),
        stepover: None,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom: -4.0,
            step_down: 4.0,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        stock_to_leave: 0.0,
        cutting: cutting(),
        entry: Entry::Helix {
            radius: 2.0,
            angle: 3.0,
        },
        adaptive,
        finish: Default::default(),
    }
}

#[test]
fn a_cancel_stops_the_rings_and_the_passes_of_a_pocket() {
    let tool = Tool::flat_end_mill(1, 6.0);
    stops("rings", &|| pocket(&square(None), &tool));
    stops("adaptive", &|| {
        pocket(&square(Some(Adaptive::default())), &tool)
    });
}

#[test]
fn a_cancel_stops_the_passes_over_a_surface() {
    let phis: Vec<f64> = (0..=6).map(|k| f64::from(k) * 15f64.to_radians()).collect();
    let surface = Surface::new(&hemisphere([0.0, 0.0, 0.0], 10.0, &phis, 24)).unwrap();
    let heights = Heights {
        clearance: 25.0,
        retract: 15.0,
        feed: None,
    };
    let passes = RasterOp {
        boundary: None,
        angle: 0.0,
        stepover: Some(2.0),
        top: 10.0,
        bottom: 0.0,
        heights,
        stock_to_leave: 0.0,
        max_slope: None,
        cutting: cutting(),
        tolerance: Some(0.05),
    };
    stops("raster", &|| raster(&passes, &surface, &ball(1, 6.0)));
    let levels = WaterlineOp {
        boundary: None,
        depths: Depths {
            top: 10.0,
            bottom: 1.0,
            step_down: 2.0,
        },
        heights,
        direction: Direction::Climb,
        stock_to_leave: 0.0,
        min_slope: None,
        cutting: cutting(),
        tolerance: Some(0.05),
        ramp: None,
    };
    stops("waterline", &|| waterline(&levels, &surface, &ball(1, 6.0)));
}
