// SPDX-License-Identifier: MIT
//! The reader on the sample board (`testdata/sample.kicad_pcb`, written
//! for these tests) and on small boards of the older formats.

use std::path::{Path, PathBuf};

use crate::*;

fn sample() -> Board {
    parse_board(SAMPLE_BOARD).expect("the sample board reads")
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn near2(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn footprint<'a>(board: &'a Board, reference: &str) -> &'a Footprint {
    board
        .footprints
        .iter()
        .find(|f| f.reference == reference)
        .unwrap_or_else(|| panic!("no footprint {reference}"))
}

#[test]
fn the_sample_board_s_outline_is_one_area_with_its_cutout() {
    let board = sample();
    assert!(near(board.thickness, 1.6));
    assert_eq!(board.version, 20240108);
    let (areas, open) = outline_areas(&board);
    assert_eq!(open, 0, "every outline curve closes");
    assert_eq!(areas.len(), 1, "{areas:?}");
    let area = &areas[0];
    // Four lines and the rounded corner, from the place origin (0, 30) of
    // the file, y up: the board lies in x 0..50, y 0..30.
    assert_eq!(area.outer.segs.len(), 5);
    let arcs = area
        .outer
        .segs
        .iter()
        .filter(|s| matches!(s, Seg::Arc { .. }))
        .count();
    assert_eq!(arcs, 1);
    let [lo, hi] = area.outer.bounds();
    assert!(near2(lo, [0.0, 0.0]) && (hi[0] - 50.0).abs() < 1e-3 && (hi[1] - 30.0).abs() < 1e-3);
    // The rounded corner is at the board's lower right, y up: x 50, y 0.
    let corner = area.outer.segs.iter().find_map(|s| match s {
        Seg::Arc { center, .. } => Some(*center),
        _ => None,
    });
    // The file gives the arc's middle point to 6 decimals, so its centre is
    // found within a few micrometres.
    let corner = corner.unwrap();
    assert!(
        (corner[0] - 47.0).abs() < 1e-5 && (corner[1] - 3.0).abs() < 1e-5,
        "{corner:?}"
    );
    // The corners meet: each curve starts where the one before ends.
    let n = area.outer.segs.len();
    for i in 0..n {
        let (_, end) = area.outer.segs[i].ends().unwrap();
        let (start, _) = area.outer.segs[(i + 1) % n].ends().unwrap();
        assert_eq!(end, start);
    }
    // The round cutout is its hole.
    assert_eq!(area.holes.len(), 1);
    match area.holes[0].segs.as_slice() {
        [Seg::Circle { center, radius }] => {
            assert!(near2(*center, [40.0, 10.0]) && near(*radius, 1.5));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn holes_are_drilled_as_chosen() {
    let board = sample();
    let all = holes(&board, HoleChoice::All);
    // Two header pins, two mounting holes, a via.
    assert_eq!(all.len(), 5, "{all:?}");
    let at = |p: P2| all.iter().find(|h| near2(h.center, p));
    let mounting = at([4.0, 26.0]).expect("H1 at (4, 4) in the file");
    assert!(near(mounting.width, 3.2) && mounting.is_round());
    assert!(at([4.0, 4.0]).is_some(), "H2");
    assert!(near(at([25.0, 8.0]).expect("the via").width, 0.3));
    assert!(near(at([10.0, 12.0]).expect("pin 1").width, 1.0));
    // Pin 2, 2.54 mm from pin 1 along the footprint turned 90 degrees on
    // the bottom.
    assert!(at([7.46, 12.0]).is_some(), "pin 2: {all:?}");

    let mounting: Vec<Drill> = holes(&board, HoleChoice::Mounting);
    assert_eq!(mounting.len(), 2, "{mounting:?}");
    assert!(mounting.iter().all(|h| near(h.width, 3.2)));
    assert!(holes(&board, HoleChoice::None).is_empty());
    // None of them overlaps another: one group.
    assert_eq!(separate_holes(&all).len(), 1);
}

#[test]
fn overlapping_holes_go_into_groups_of_their_own() {
    let hole = |x: f64, d: f64| Drill {
        center: [x, 0.0],
        width: d,
        height: d,
        angle: 0.0,
    };
    let groups = separate_holes(&[hole(0.0, 2.0), hole(1.5, 2.0), hole(10.0, 1.0)]);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].len(), 2);
    assert_eq!(groups[1].len(), 1);
}

#[test]
fn footprints_are_placed_with_their_properties() {
    let board = sample();
    assert_eq!(board.footprints.len(), 5);
    let r1 = footprint(&board, "R1");
    assert_eq!(r1.lib_id, "Resistor_SMD:R_0603_1608Metric");
    assert_eq!(r1.name(), "R_0603_1608Metric");
    assert_eq!(r1.value, "10k");
    assert!(near2(r1.position, [20.0, 15.0]) && near(r1.angle, 90.0) && !r1.bottom);
    assert!(r1.is_part() && !r1.is_mounting_hole());
    // The empty Datasheet is left out; Footprint, Description and MPN kept.
    let keys: Vec<&str> = r1.properties.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["Footprint", "Description", "MPN"]);
    assert_eq!(r1.models.len(), 1);
    assert_eq!(r1.models[0].path, "${KIPRJMOD}/3d/R_0603_1608Metric.wrl");

    let j1 = footprint(&board, "J1");
    assert!(j1.bottom && near2(j1.position, [10.0, 12.0]) && near(j1.angle, 90.0));
    assert_eq!(j1.value, "Conn_01x02");
    assert_eq!(j1.models[0].rotate, [0.0, 0.0, 90.0]);
    // Its courtyard in its own coordinates: the file's, as it is turned
    // over by its placement.
    let [lo, hi] = j1.footprint_box().unwrap();
    assert!(
        near2(lo, [-1.8, -4.35]) && near2(hi, [1.8, 1.8]),
        "{lo:?} {hi:?}"
    );

    // On the top, its own y is the file's negated.
    let [lo, hi] = r1.footprint_box().unwrap();
    assert!(near2(lo, [-1.48, -0.73]) && near2(hi, [1.48, 0.73]));

    let h1 = footprint(&board, "H1");
    assert!(h1.is_mounting_hole() && !h1.is_part());
    let parts = board.footprints.iter().filter(|f| f.is_part()).count();
    assert_eq!(parts, 3);
}

#[test]
fn copper_and_silkscreen_of_each_side() {
    let board = sample();
    // Top: four resistor pads, the header's two rings, H2's ring, the
    // via's ring and the track.
    let top = copper(&board, true);
    assert_eq!(top.len(), 9, "{top:?}");
    // Bottom: the header's rings, H2's ring, the via.
    let bottom = copper(&board, false);
    assert_eq!(bottom.len(), 4, "{bottom:?}");
    // The board's line and R1's line on the top; no drawn item below.
    assert_eq!(silkscreen(&board, true).len(), 2);
    assert!(silkscreen(&board, false).is_empty());
    // R1's and R2's references and the board's text on the top, J1's
    // reference on the bottom; hidden ones are not counted.
    assert_eq!(board.silk_texts, [3, 1]);
}

#[test]
fn a_rotated_pad_s_outline_turns_with_it() {
    let board = sample();
    let r1 = footprint(&board, "R1");
    // Pad 2 of R1 (0.8 × 0.95, turned 90 degrees with the footprint) lies
    // 0.825 mm towards +y on the board, y up, from (20, 15).
    let pad = r1.pads.iter().find(|p| p.number == "2").unwrap();
    let [lo, hi] = pad.copper[0].outer.bounds();
    let center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    assert!(near2(center, [20.0, 15.825]), "{center:?}");
    assert!((hi[0] - lo[0] - 0.95).abs() < 1e-3, "{lo:?} {hi:?}");
    assert!((hi[1] - lo[1] - 0.8).abs() < 1e-3, "{lo:?} {hi:?}");
}

#[test]
fn model_paths_take_their_variables_and_a_step_file_beside_a_vrml_one() {
    let dir = Path::new("/boards/demo");
    let files: Vec<PathBuf> = vec![
        PathBuf::from("/boards/demo/3d/R_0603_1608Metric.step"),
        PathBuf::from("/lib/3d/Package.3dshapes/QFN.wrl"),
        PathBuf::from("/lib/3d/Package.3dshapes/SOT.step"),
        PathBuf::from("/boards/demo/part.stpz"),
    ];
    let exists = |p: &Path| files.iter().any(|f| f == p);
    let env = |name: &str| (name == "KICAD8_3DMODEL_DIR").then(|| "/lib/3d".to_owned());
    let find = |path: &str| find_model(path, dir, &env, &exists);
    assert_eq!(
        find("${KIPRJMOD}/3d/R_0603_1608Metric.wrl"),
        ModelFile::Found(PathBuf::from("/boards/demo/3d/R_0603_1608Metric.step"))
    );
    assert_eq!(
        find("${KICAD8_3DMODEL_DIR}/Package.3dshapes/SOT.step"),
        ModelFile::Found(PathBuf::from("/lib/3d/Package.3dshapes/SOT.step"))
    );
    assert_eq!(
        find("$(KICAD8_3DMODEL_DIR)/Package.3dshapes/QFN.wrl"),
        ModelFile::Vrml(PathBuf::from("/lib/3d/Package.3dshapes/QFN.wrl"))
    );
    assert_eq!(
        find("part.stpz"),
        ModelFile::Unsupported(PathBuf::from("/boards/demo/part.stpz"))
    );
    assert_eq!(find("${KIPRJMOD}/3d/none.step"), ModelFile::Missing);
    assert_eq!(
        find("${MY_PARTS}/x.step"),
        ModelFile::Unset("MY_PARTS".to_owned())
    );
}

#[test]
fn the_older_format_reads_too() {
    // A module of the format before version 6: unquoted names, the older
    // arc (its centre and start, an angle), texts as fp_text, the model's
    // offset in inches as `at`.
    let text = r#"(kicad_pcb (version 20171130) (host pcbnew 5.1)
  (general (thickness 1.2))
  (module Lib:Part (layer F.Cu) (at 10 10 180)
    (fp_text reference U1 (at 0 0) (layer F.SilkS))
    (fp_text value LM358 (at 0 0) (layer F.Fab))
    (pad 1 thru_hole circle (at 1 0 180) (size 1.5 1.5) (drill oval 0.8 1.6) (layers *.Cu *.Mask))
    (model Lib.3dshapes/Part.wrl (at (xyz 0.1 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))
  (gr_line (start 0 0) (end 20 0) (layer Edge.Cuts) (width 0.1))
  (gr_line (start 20 0) (end 20 20) (layer Edge.Cuts) (width 0.1))
  (gr_arc (start 10 20) (end 20 20) (angle 180) (layer Edge.Cuts) (width 0.1))
  (gr_line (start 0 20) (end 0 0) (layer Edge.Cuts) (width 0.1)))"#;
    let board = parse_board(text).unwrap();
    assert!(near(board.thickness, 1.2));
    let u1 = footprint(&board, "U1");
    assert_eq!(u1.value, "LM358");
    assert!(near(u1.models[0].offset[0], 2.54));
    let (areas, open) = outline_areas(&board);
    assert_eq!((areas.len(), open), (1, 0), "{areas:?}");
    // The half circle bulges below the square (y down in the file).
    let [lo, _] = areas[0].outer.bounds();
    assert!((lo[1] + 30.0).abs() < 0.05, "{lo:?}");
    // The slot of pad 1: 0.8 × 1.6, its long side along y turned 180
    // degrees, so still along y.
    let d = u1.pads[0].drill.unwrap();
    assert!(!d.is_round() && near(d.width, 0.8) && near(d.height, 1.6));
    assert!(near2(d.center, [9.0, -10.0]), "{:?}", d.center);
}

#[test]
fn a_damaged_or_other_file_is_refused_in_words() {
    assert!(
        parse_board("(kicad_pcb (version 1)")
            .unwrap_err()
            .contains("a list is not closed")
    );
    assert!(
        parse_board("(kicad_sch (version 1))")
            .unwrap_err()
            .contains("not a printed circuit board")
    );
    assert!(parse_board("hello").is_err());
}

#[test]
fn an_outline_that_does_not_close_is_counted() {
    let text = r#"(kicad_pcb (version 20240108)
  (gr_line (start 0 0) (end 10 0) (layer "Edge.Cuts"))
  (gr_line (start 10 0) (end 10 10) (layer "Edge.Cuts"))
  (gr_rect (start 20 0) (end 30 10) (layer "Edge.Cuts")))"#;
    let board = parse_board(text).unwrap();
    let (areas, open) = outline_areas(&board);
    assert_eq!(areas.len(), 1);
    assert_eq!(open, 2);
}
