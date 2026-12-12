// SPDX-License-Identifier: MIT
//! Sort by tool (PT3): footprints, dependencies, the sort and its words.

use crate::sort::*;
use crate::toolpath::{Move, Toolpath};

/// A square cut around (x, y), `half` from its middle, at Z -1, reached by
/// a rapid.
fn square(x: f64, y: f64, half: f64) -> Toolpath {
    let corner = |dx: f64, dy: f64| [x + dx * half, y + dy * half, -1.0];
    Toolpath {
        moves: vec![
            Move::Rapid {
                to: [x - half, y - half, 5.0],
            },
            Move::Line {
                to: corner(-1.0, -1.0),
                feed: 100.0,
            },
            Move::Line {
                to: corner(1.0, -1.0),
                feed: 100.0,
            },
            Move::Line {
                to: corner(1.0, 1.0),
                feed: 100.0,
            },
            Move::Line {
                to: corner(-1.0, 1.0),
                feed: 100.0,
            },
            Move::Line {
                to: corner(-1.0, -1.0),
                feed: 100.0,
            },
            Move::Rapid {
                to: [x - half, y - half, 5.0],
            },
        ],
        ..Default::default()
    }
}

/// A full circle of radius `r` about (x, y).
fn circle(x: f64, y: f64, r: f64) -> Toolpath {
    Toolpath {
        moves: vec![
            Move::Rapid {
                to: [x + r, y, 5.0],
            },
            Move::Line {
                to: [x + r, y, -1.0],
                feed: 100.0,
            },
            Move::Arc {
                to: [x + r, y, -1.0],
                center: [x, y],
                ccw: true,
                feed: 100.0,
            },
        ],
        ..Default::default()
    }
}

fn item(tool: u32) -> SortItem {
    SortItem {
        tools: vec![tool],
        ..Default::default()
    }
}

#[test]
fn far_apart_cuts_do_not_overlap_and_close_ones_do() {
    let a = square(0.0, 0.0, 10.0);
    let b = square(100.0, 0.0, 10.0);
    // 25 from a's edge: a 3 mm tool each way leaves a gap; 30 mm each way does not.
    let c = square(0.0, 35.0, 10.0);
    let small = overlaps(&[
        Some(vec![(&a, 1.5)]),
        Some(vec![(&b, 1.5)]),
        Some(vec![(&c, 1.5)]),
    ]);
    assert!(!small[0][1] && !small[0][2] && !small[1][2]);
    let wide = overlaps(&[Some(vec![(&a, 15.0)]), Some(vec![(&c, 15.0)])]);
    assert!(wide[0][1] && wide[1][0]);
}

#[test]
fn an_arc_covers_its_whole_circle_and_rapids_nothing() {
    // The circle about (0, 0) of radius 20 passes (0, 20); a cut there
    // overlaps it, one at the middle with a small tool does not.
    let ring = circle(0.0, 0.0, 20.0);
    let top = square(0.0, 20.0, 1.0);
    let middle = square(0.0, 0.0, 1.0);
    let o = overlaps(&[
        Some(vec![(&ring, 1.0)]),
        Some(vec![(&top, 1.0)]),
        Some(vec![(&middle, 1.0)]),
    ]);
    assert!(o[0][1]);
    assert!(!o[0][2]);
    // A rapid straight across the middle cuts nothing.
    let across = Toolpath {
        moves: vec![
            Move::Rapid {
                to: [-30.0, 0.0, 5.0],
            },
            Move::Rapid {
                to: [30.0, 0.0, 5.0],
            },
        ],
        ..Default::default()
    };
    let o = overlaps(&[Some(vec![(&across, 5.0)]), Some(vec![(&middle, 1.0)])]);
    assert!(!o[0][1]);
}

#[test]
fn an_item_not_known_overlaps_everything() {
    let a = square(0.0, 0.0, 5.0);
    let b = square(500.0, 0.0, 5.0);
    let o = overlaps(&[Some(vec![(&a, 1.0)]), None, Some(vec![(&b, 1.0)])]);
    assert!(o[0][1] && o[1][2] && !o[0][2]);
    // Nothing cuts at all: still only the unknown one.
    let o = overlaps(&[None, Some(vec![])]);
    assert!(o[0][1]);
}

#[test]
fn independent_items_group_by_tool_in_their_order() {
    // T1 T2 T1 T2, nothing shared: T1 T1 T2 T2, 2 tool changes from 4.
    let items = vec![item(1), item(2), item(1), item(2)];
    let tools: Vec<Vec<u32>> = items.iter().map(|i| i.tools.clone()).collect();
    let none = vec![vec![false; 4]; 4];
    let needs = dependencies(&tools, &none);
    // Each needs the earlier of its tool only.
    assert_eq!(needs[2], vec![0]);
    assert_eq!(needs[3], vec![1]);
    let items: Vec<SortItem> = items
        .into_iter()
        .zip(needs)
        .map(|(i, n)| SortItem { needs: n, ..i })
        .collect();
    let sorted = by_tool(&items);
    assert_eq!(sorted.order, vec![0, 2, 1, 3]);
    assert!(sorted.kept.is_empty());
    assert_eq!(tool_changes(&items, &[0, 1, 2, 3]), 4);
    assert_eq!(tool_changes(&items, &sorted.order), 2);
}

#[test]
fn an_item_never_moves_ahead_of_one_it_depends_on() {
    // Rough T1, finish T2 over it, rough T1 elsewhere, chamfer T3 over the
    // first: the second roughing joins the first; the finish stays after
    // the first roughing; the chamfer after the finish.
    let o = |pairs: &[(usize, usize)]| {
        let mut m = vec![vec![false; 4]; 4];
        for &(i, j) in pairs {
            m[i][j] = true;
            m[j][i] = true;
        }
        m
    };
    let tools = vec![vec![1], vec![2], vec![1], vec![3]];
    let needs = dependencies(&tools, &o(&[(0, 1), (0, 3), (1, 3)]));
    let items: Vec<SortItem> = tools
        .into_iter()
        .zip(needs)
        .map(|(tools, needs)| SortItem {
            tools,
            needs,
            fixed: false,
        })
        .collect();
    let sorted = by_tool(&items);
    assert_eq!(sorted.order, vec![0, 2, 1, 3]);
    // A T1 cut over the finish (index 2 overlapping 1) stays after it, and
    // is told so.
    let tools = vec![vec![1], vec![2], vec![1]];
    let needs = dependencies(
        &tools,
        &o(&[(1, 2)])[..3]
            .iter()
            .map(|r| r[..3].to_vec())
            .collect::<Vec<_>>(),
    );
    let items: Vec<SortItem> = tools
        .into_iter()
        .zip(needs)
        .map(|(tools, needs)| SortItem {
            tools,
            needs,
            fixed: false,
        })
        .collect();
    let sorted = by_tool(&items);
    assert_eq!(sorted.order, vec![0, 1, 2]);
    assert_eq!(sorted.kept, vec![(2, Kept::After(1))]);
}

#[test]
fn nothing_moves_past_a_fixed_item() {
    // T1 T2 [fixed T3] T1 T2: the halves sort apart.
    let tools = vec![vec![1], vec![2], vec![3], vec![1], vec![2]];
    let none = vec![vec![false; 5]; 5];
    let needs = dependencies(&tools, &none);
    let items: Vec<SortItem> = tools
        .into_iter()
        .zip(needs)
        .enumerate()
        .map(|(i, (tools, needs))| SortItem {
            tools,
            needs,
            fixed: i == 2,
        })
        .collect();
    let sorted = by_tool(&items);
    assert_eq!(sorted.order, vec![0, 1, 2, 3, 4]);
    assert_eq!(sorted.kept, vec![(3, Kept::Fixed(2)), (4, Kept::Fixed(2))]);
}

#[test]
fn a_block_of_several_tools_moves_whole_and_the_tool_carries_on() {
    // A pattern T1 then T2, a T3 cut, a T2 cut: the T2 cut joins the
    // block's end tool.
    let tools = vec![vec![1, 2], vec![3], vec![2]];
    let none = vec![vec![false; 3]; 3];
    let needs = dependencies(&tools, &none);
    assert_eq!(needs[2], vec![0]);
    let items: Vec<SortItem> = tools
        .into_iter()
        .zip(needs)
        .map(|(tools, needs)| SortItem {
            tools,
            needs,
            fixed: false,
        })
        .collect();
    let sorted = by_tool(&items);
    assert_eq!(sorted.order, vec![0, 2, 1]);
    assert_eq!(tool_changes(&items, &sorted.order), 3);
}

#[test]
fn already_in_tool_order_is_left_as_it_is() {
    let tools = vec![vec![1], vec![1], vec![2], vec![3]];
    let none = vec![vec![false; 4]; 4];
    let needs = dependencies(&tools, &none);
    let items: Vec<SortItem> = tools
        .into_iter()
        .zip(needs)
        .map(|(tools, needs)| SortItem {
            tools,
            needs,
            fixed: false,
        })
        .collect();
    assert_eq!(by_tool(&items).order, vec![0, 1, 2, 3]);
}
