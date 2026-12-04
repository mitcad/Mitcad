// SPDX-License-Identifier: MIT
//! The outlines of the stand-ins of footprints without a model and the
//! parts left out of the bill of materials (mitcad#3193), on the stand-ins
//! board (`testdata/stand_ins.kicad_pcb`, written for these tests).

use crate::*;

fn board() -> Board {
    parse_board(STAND_INS_BOARD).expect("the stand-ins board reads")
}

fn footprint<'a>(board: &'a Board, reference: &str) -> &'a Footprint {
    board
        .footprints
        .iter()
        .find(|f| f.reference == reference)
        .unwrap_or_else(|| panic!("no footprint {reference}"))
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn near2(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

/// The source of the first outline tried and its loops.
fn first(f: &Footprint) -> (OutlineSource, Vec<Loop>) {
    f.stand_in_outlines()
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("{} has no outline", f.reference))
}

/// A loop's corners (the starts of its lines).
fn corners(l: &Loop) -> Vec<P2> {
    l.segs
        .iter()
        .map(|s| match s {
            Seg::Line { start, .. } => *start,
            other => panic!("not a line: {other:?}"),
        })
        .collect()
}

#[test]
fn an_l_shaped_courtyard_keeps_its_shape() {
    let b = board();
    let u1 = footprint(&b, "U1");
    let (source, loops) = first(u1);
    assert_eq!(source, OutlineSource::Courtyard);
    assert_eq!(loops.len(), 1);
    // Six corners, the file's y negated (a footprint on the top).
    let mut found = corners(&loops[0]);
    found.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let expected = [
        [-3.0, -2.0],
        [-3.0, 2.0],
        [0.0, -2.0],
        [0.0, 0.0],
        [3.0, 0.0],
        [3.0, 2.0],
    ];
    assert_eq!(found.len(), 6, "{found:?}");
    for (a, b) in found.iter().zip(expected) {
        assert!(near2(*a, b), "{found:?}");
    }
    assert!(near(loops[0].signed_area().abs(), 18.0));
    // The fabrication outline and the pads come after it.
    let sources: Vec<OutlineSource> = u1.stand_in_outlines().iter().map(|(s, _)| *s).collect();
    assert_eq!(
        sources,
        [
            OutlineSource::Courtyard,
            OutlineSource::Fabrication,
            OutlineSource::Pads
        ]
    );
}

#[test]
fn without_a_courtyard_the_fabrication_then_the_silkscreen_outline() {
    let b = board();
    // Only a fabrication outline (its silkscreen line does not close).
    let (source, loops) = first(footprint(&b, "U2"));
    assert_eq!(source, OutlineSource::Fabrication);
    assert_eq!(loops.len(), 1);
    let [lo, hi] = loops[0].bounds();
    assert!(
        near2(lo, [-2.0, -1.0]) && near2(hi, [2.0, 1.0]),
        "{lo:?} {hi:?}"
    );
    // Only a silkscreen outline: its rectangle, not the pin marks beside
    // it (an open circle that holds no pad, a filled triangle).
    let u3 = footprint(&b, "U3");
    assert_eq!(u3.silkscreen.len(), 5, "{:?}", u3.silkscreen);
    let (source, loops) = first(u3);
    assert_eq!(source, OutlineSource::Silkscreen);
    assert_eq!(loops.len(), 1, "{loops:?}");
    let [lo, hi] = loops[0].bounds();
    assert!(
        near2(lo, [-3.0, -1.5]) && near2(hi, [3.0, 1.5]),
        "{lo:?} {hi:?}"
    );
}

#[test]
fn a_courtyard_that_crosses_itself_gives_way_to_the_fabrication_outline() {
    let b = board();
    let u4 = footprint(&b, "U4");
    let (loops, open) = chain(&u4.courtyard);
    assert_eq!((loops.len(), open), (1, 0));
    assert!(!loops[0].is_simple());
    let (source, loops) = first(u4);
    assert_eq!(source, OutlineSource::Fabrication);
    let [lo, hi] = loops[0].bounds();
    assert!(
        near2(lo, [-1.5, -0.8]) && near2(hi, [1.5, 0.8]),
        "{lo:?} {hi:?}"
    );
}

#[test]
fn a_slot_s_pad_extent_is_its_size_turned_as_its_pad() {
    let b = board();
    // A 4 × 1.5 mm slot turned with its footprint by 30 degrees: 4 × 1.5 in
    // the footprint's own coordinates, not a 4 × 4 square.
    let h1 = footprint(&b, "H1");
    let [lo, hi] = h1.pad_extent.unwrap();
    assert!(
        near2(lo, [-2.0, -0.75]) && near2(hi, [2.0, 0.75]),
        "{lo:?} {hi:?}"
    );
    let (source, loops) = first(h1);
    assert_eq!(source, OutlineSource::Pads);
    let [lo, hi] = loops[0].bounds();
    assert!(near2(lo, [-2.0, -0.75]) && near2(hi, [2.0, 0.75]));
    // One turned 90 degrees on its own, 1 mm along x: 1.5 × 4 there.
    let [lo, hi] = footprint(&b, "H2").pad_extent.unwrap();
    assert!(
        near2(lo, [0.25, -2.0]) && near2(hi, [1.75, 2.0]),
        "{lo:?} {hi:?}"
    );
}

#[test]
fn parts_left_out_of_the_bill_of_materials_are_told_from_board_only_ones() {
    let b = board();
    for reference in ["C1", "C2"] {
        let f = footprint(&b, reference);
        assert!(!f.is_part() && f.is_bom_excluded(), "{reference}");
    }
    let g1 = footprint(&b, "G1");
    assert!(!g1.is_part() && !g1.is_bom_excluded());
    let r1 = footprint(&b, "R1");
    assert!(r1.is_part() && !r1.is_bom_excluded());
    // C1 is on the bottom.
    assert!(footprint(&b, "C1").bottom);
}

#[test]
fn a_loop_that_crosses_itself_is_not_simple() {
    let square = Loop::polygon(&[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]);
    assert!(square.is_simple());
    let bowtie = Loop::polygon(&[[0.0, 0.0], [2.0, 2.0], [2.0, 0.0], [0.0, 2.0]]);
    assert!(!bowtie.is_simple());
    assert!(Loop::circle([0.0, 0.0], 1.0).is_simple());
    // A loop that comes back to a corner it passed touches itself.
    let touching = Loop::polygon(&[
        [0.0, 0.0],
        [2.0, 0.0],
        [1.0, 1.0],
        [2.0, 2.0],
        [0.0, 2.0],
        [1.0, 1.0],
    ]);
    assert!(!touching.is_simple());
}
