// SPDX-License-Identifier: MIT
//! Straight cuts on a cabinet of 12 mm plywood (kerf 4, no trim): its
//! sheets are the fewest there can be, by hand and by the search's own
//! bound.

use super::*;

const RULES: Rules = Rules {
    kerf: 4.0,
    trim: 0.0,
};

/// The cabinet's parts of depth `d` on a sheet whose grain runs along its
/// height: the long ones along the grain, the 40 shelves' 405 side along it
/// (`locked`) or free; without the 2145 long top and bottom when they do
/// not fit.
fn cabinet(d: f64, height: f64, locked: bool) -> (Vec<Kind>, Vec<Stock>) {
    let long = |length: f64, count| Kind {
        size: [d, length],
        upright: true,
        turned: false,
        count,
    };
    let mut kinds = vec![
        long(1996.0, 6),
        Kind {
            size: [d, 405.0],
            upright: true,
            turned: !locked,
            count: 14 + 18,
        },
    ];
    if height > 2145.0 {
        kinds.push(long(2145.0, 2));
    }
    let stock = Stock {
        size: [1220.0, height],
        count: None,
    };
    (kinds, vec![stock])
}

fn laid(kinds: &[Kind], stocks: &[Stock], rules: Rules) -> Layout {
    let layout = lay_out(kinds, stocks, rules, &|| true).unwrap();
    // Every part is there, inside its sheet and a kerf from the others.
    let mut found = vec![0; kinds.len()];
    for sheet in &layout.sheets {
        let leaves = sheet.piece.leaves();
        for (i, a) in leaves.iter().enumerate() {
            if let PieceOf::Part { kind, turned } = a.of {
                found[kind] += sheet.copies;
                let [w, h] = kinds[kind].size;
                assert_eq!(a.size, if turned { [h, w] } else { [w, h] });
                assert!(if turned {
                    kinds[kind].turned
                } else {
                    kinds[kind].upright
                });
            }
            for k in 0..2 {
                assert!(a.at[k] >= rules.trim - 1e-9);
                let end = a.at[k] + a.size[k];
                assert!(end <= stocks[sheet.stock].size[k] - rules.trim + 1e-9);
            }
            for b in &leaves[..i] {
                assert!((0..2).any(|k| {
                    a.at[k] + a.size[k] + rules.kerf <= b.at[k] + 1e-9
                        || b.at[k] + b.size[k] + rules.kerf <= a.at[k] + 1e-9
                }));
            }
        }
    }
    let wanted: Vec<u32> = kinds.iter().map(|k| k.count).collect();
    assert_eq!(found, wanted);
    layout
}

#[test]
fn a_cabinet_takes_the_fewest_sheets() {
    for (height, d, locked, sheets) in [
        (2215.0, 605.0, true, 8),
        (2215.0, 605.0, false, 8),
        (2076.0, 605.0, true, 7),
        (2076.0, 605.0, false, 7),
        (2215.0, 610.0, true, 15),
        (2215.0, 610.0, false, 9),
        (2076.0, 610.0, true, 13),
        (2076.0, 610.0, false, 8),
        // The deepest cabinet two of whose strips fit: 608 + 4 + 608.
        (2215.0, 608.0, true, 8),
        (2215.0, 609.0, true, 15),
    ] {
        let (kinds, stocks) = cabinet(d, height, locked);
        let layout = laid(&kinds, &stocks, RULES);
        assert_eq!(
            (layout.count(), layout.bound),
            (sheets, sheets),
            "{height} {d} {locked}"
        );
    }
}

#[test]
fn a_trim_takes_its_room_at_every_edge() {
    let (kinds, stocks) = cabinet(605.0, 2215.0, true);
    let trimmed = |trim| laid(&kinds, &stocks, Rules { trim, ..RULES }).count();
    assert_eq!(trimmed(3.0), 8);
    assert_eq!(trimmed(4.0), 15);
}

#[test]
fn the_last_sheet_keeps_its_rest_in_one_piece() {
    let (kinds, stocks) = cabinet(605.0, 2076.0, true);
    let layout = laid(&kinds, &stocks, RULES);
    let copies: Vec<u32> = layout.sheets.iter().map(|s| s.copies).collect();
    assert_eq!(copies, [3, 3, 1]);
    // Two shelves off the end of the last sheet.
    let rest = layout.sheets[2].largest_waste().unwrap();
    assert_eq!(rest.size, [1220.0, 1667.0]);
    assert_eq!(layout.sheets[2].cuts, 3);
}

#[test]
fn parts_too_large_and_sheets_that_run_out_are_said() {
    let (mut kinds, mut stocks) = cabinet(605.0, 2076.0, true);
    stocks[0].count = Some(6);
    let stopped = lay_out(&kinds, &stocks, RULES, &|| true);
    assert_eq!(stopped, Err(Stopped::NoSheetLeft));
    stocks[0].count = Some(7);
    laid(&kinds, &stocks, RULES);
    kinds.push(Kind {
        size: [605.0, 2145.0],
        upright: true,
        turned: false,
        count: 2,
    });
    let stopped = lay_out(&kinds, &stocks, RULES, &|| true);
    assert_eq!(stopped, Err(Stopped::FitsNoSheet(2)));
    assert_eq!(
        lay_out(&kinds[..2], &stocks, RULES, &|| false),
        Err(Stopped::Cancelled)
    );
}

#[test]
fn a_smaller_sheet_is_taken_where_as_many_do() {
    let kinds = [Kind {
        size: [500.0, 700.0],
        upright: true,
        turned: true,
        count: 5,
    }];
    let stock = |size, count| Stock { size, count };
    let stocks = [
        stock([1220.0, 2440.0], None),
        stock([600.0, 800.0], Some(2)),
    ];
    let layout = laid(&kinds, &stocks, RULES);
    assert_eq!(layout.count(), 1);
    let one = [Kind {
        count: 1,
        ..kinds[0].clone()
    }];
    let layout = laid(&one, &stocks, RULES);
    assert_eq!((layout.count(), layout.sheets[0].stock), (1, 1));
}

/// How a sheet is cut first: across an axis, into pieces of these sizes
/// along it.
fn first_cut(sheet: &Sheet) -> (usize, Vec<f64>) {
    let PieceOf::Cut { axis, pieces } = &sheet.piece.of else {
        panic!("a sheet that is not cut");
    };
    (*axis, pieces.iter().map(|p| p.size[*axis]).collect())
}

#[test]
fn a_full_sheet_is_ripped_into_strips_of_parts_laid_one_way() {
    // On a longer sheet the last pair of shelves would also go turned, with
    // a larger scrap beside it; no such sheet, whatever the grain.
    for locked in [true, false] {
        let (kinds, stocks) = cabinet(605.0, 2440.0, locked);
        let layout = laid(&kinds, &stocks, RULES);
        assert_eq!((layout.count(), layout.bound), (7, 7));
        let (last, full) = layout.sheets.split_last().unwrap();
        for sheet in full {
            assert_eq!(first_cut(sheet), (0, vec![605.0, 605.0, 2.0]), "{sheet:?}");
            for leaf in sheet.piece.leaves() {
                assert!(!matches!(leaf.of, PieceOf::Part { turned: true, .. }));
            }
        }
        let shelves = full.iter().find(|s| s.copies == 2).unwrap();
        assert_eq!((shelves.cuts, shelves.settings), (12, 2));
        // The one with a piece of use left over is cut across for it.
        let rest = last.largest_waste().unwrap();
        assert_eq!((last.copies, rest.size), (1, [1220.0, 1213.0]));
    }
}
