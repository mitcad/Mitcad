// SPDX-License-Identifier: MIT
//! Tests of nesting parts on stock sheets and of the job's PDF pages
//! (mitcad#3362).

use super::*;

fn rect(w: f64, h: f64) -> Vec<P2> {
    vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]
}

fn item(w: f64, h: f64, shape: usize) -> NestItem {
    NestItem {
        polygon: rect(w, h),
        angles: grain_angles(None, 0.0),
        shape,
        holes: Vec::new(),
        margin: 0.0,
    }
}

fn stock(w: f64, h: f64, count: Option<u32>) -> NestStock {
    NestStock {
        contour: rect(w, h),
        count,
        offcut: false,
    }
}

/// An L-shaped offcut: 1000 × 1000 with its upper right 600 × 600 gone.
fn l_offcut() -> NestStock {
    NestStock {
        contour: vec![
            [0.0, 0.0],
            [1000.0, 0.0],
            [1000.0, 400.0],
            [400.0, 400.0],
            [400.0, 1000.0],
            [0.0, 1000.0],
        ],
        count: None,
        offcut: true,
    }
}

const RULES: NestRules = NestRules {
    spacing: 8.0,
    edge: 10.0,
};

/// The room between two closed boundaries measured between every two of
/// their sides, negative when they cross: what [`Placed::room`] is checked
/// against.
fn room(a: &[P2], b: &[P2]) -> f64 {
    let sides = |polygon: &[P2]| -> Vec<(P2, P2)> {
        let next = polygon.iter().cycle().skip(1);
        polygon.iter().copied().zip(next.copied()).collect()
    };
    let mut least = f64::INFINITY;
    for (p0, p1) in sides(a) {
        for (q0, q1) in sides(b) {
            if crosses(p0, p1, q0, q1) {
                return -1.0;
            }
            least = least.min(segments_apart(p0, p1, q0, q1));
        }
    }
    least
}

fn placed_polygon(items: &[NestItem], p: &NestPlacement) -> Vec<P2> {
    items[p.item]
        .polygon
        .iter()
        .map(|q| placed_point(*q, p.degrees, p.at))
        .collect()
}

/// Every part in its stock with the edge clearance, the parts apart by
/// the spacing.
fn check_layout(items: &[NestItem], stocks: &[NestStock], result: &NestResult, rules: NestRules) {
    for p in &result.placed {
        let contour = ccw(stocks[result.sheets[p.sheet]].contour.clone());
        let poly = ccw(placed_polygon(items, p));
        assert!(
            inside(&contour, poly[0]),
            "part {} is off its stock",
            p.item
        );
        let r = room(&poly, &contour);
        assert!(
            r >= rules.edge - 1e-6,
            "part {} is {r} mm from its stock's edge",
            p.item
        );
        for q in &result.placed {
            if q.sheet != p.sheet || q.item <= p.item {
                continue;
            }
            let other = ccw(placed_polygon(items, q));
            let r = room(&poly, &other);
            assert!(
                r >= rules.spacing - 1e-6 && !share(&poly, &other, r <= 1e-6),
                "parts {} and {} are {r} mm apart",
                p.item,
                q.item
            );
        }
    }
}

#[test]
fn parts_fill_sheets_with_their_spacing_and_edge_clearance() {
    let items: Vec<NestItem> = (0..30)
        .map(|i| {
            if i % 3 == 0 {
                item(700.0, 400.0, 0)
            } else {
                item(300.0, 200.0, 1)
            }
        })
        .collect();
    let stocks = vec![stock(2440.0, 1220.0, None)];
    let result = nest(&items, &stocks, RULES);
    assert!(result.unplaced.is_empty(), "{:?}", result.unplaced);
    assert_eq!(result.placed.len(), 30);
    // 10 × 0.28 m² + 20 × 0.06 m² = 4.0 m² on sheets of 2.98 m².
    assert_eq!(result.sheets.len(), 2, "{:?}", result.sheets);
    check_layout(&items, &stocks, &result, RULES);
}

#[test]
fn a_concave_offcut_is_filled_first_and_saves_a_new_sheet() {
    // Three parts that fit the offcut's legs, and one more: without the
    // offcut they need two new sheets of 1000 × 1000.
    let items = vec![
        item(900.0, 300.0, 0),
        item(300.0, 400.0, 1),
        item(250.0, 250.0, 2),
        item(900.0, 900.0, 3),
    ];
    let without = vec![stock(1000.0, 1000.0, None)];
    let alone = nest(&items, &without, RULES);
    assert_eq!(alone.sheets.len(), 2);
    let with = vec![stock(1000.0, 1000.0, None), l_offcut()];
    let result = nest(&items, &with, RULES);
    assert!(result.unplaced.is_empty(), "{:?}", result.unplaced);
    let new_sheets = result.sheets.iter().filter(|k| **k == 0).count();
    assert_eq!(new_sheets, 1, "{:?}", result.sheets);
    assert!(result.sheets.contains(&1));
    // Nothing lies in the offcut's missing corner.
    for p in result.placed.iter().filter(|p| result.sheets[p.sheet] == 1) {
        for q in placed_polygon(&items, p) {
            assert!(
                !(q[0] > 400.0 + 1e-6 && q[1] > 400.0 + 1e-6),
                "a part reaches into the missing corner: {q:?}"
            );
        }
    }
    check_layout(&items, &with, &result, RULES);
}

#[test]
fn an_offcut_left_empty_is_no_sheet() {
    let items = vec![item(900.0, 900.0, 0)];
    let stocks = vec![stock(1000.0, 1000.0, None), l_offcut()];
    let result = nest(&items, &stocks, RULES);
    assert_eq!(result.sheets, vec![0]);
    assert_eq!(result.placed[0].sheet, 0);
}

#[test]
fn grain_keeps_a_part_along_its_stock() {
    assert_eq!(grain_angles(Some(0.0), 0.0), vec![0.0, 180.0]);
    assert_eq!(grain_angles(Some(0.0), 90.0), vec![90.0, 270.0]);
    assert_eq!(grain_angles(Some(90.0), 0.0), vec![270.0, 90.0]);
    assert_eq!(grain_angles(None, 0.0).len(), 4);
    // A part 1100 long with its grain along its length on a sheet
    // 1220 × 2440 whose grain runs along its height (90°): it stands up.
    let grained = NestItem {
        angles: grain_angles(Some(0.0), 90.0),
        ..item(1100.0, 300.0, 0)
    };
    let stocks = vec![stock(1220.0, 2440.0, None)];
    let result = nest(std::slice::from_ref(&grained), &stocks, RULES);
    let p = result.placed[0];
    assert!(p.degrees == 90.0 || p.degrees == 270.0, "{}", p.degrees);
    // On a sheet 1220 wide whose grain runs along its width, a part
    // 1300 long with its grain across it fits only turned against its
    // grain, which it may not.
    let across = NestItem {
        angles: grain_angles(Some(90.0), 0.0),
        ..item(300.0, 1300.0, 0)
    };
    let wide = vec![stock(1220.0, 2440.0, None)];
    let result = nest(std::slice::from_ref(&across), &wide, RULES);
    assert_eq!(result.unplaced, vec![(0, Unplaced::FitsNoStock)]);
    // Free, it turns and fits.
    let free = NestItem {
        angles: grain_angles(None, 0.0),
        ..across
    };
    let result = nest(&[free], &wide, RULES);
    assert!(result.unplaced.is_empty());
}

#[test]
fn parts_that_fit_no_stock_or_run_out_of_it_are_listed() {
    let items = vec![
        item(3000.0, 200.0, 0),
        item(900.0, 900.0, 1),
        item(900.0, 900.0, 1),
    ];
    let stocks = vec![stock(1000.0, 1000.0, Some(1))];
    let result = nest(&items, &stocks, RULES);
    assert_eq!(
        result.unplaced,
        vec![(0, Unplaced::FitsNoStock), (2, Unplaced::NoStockLeft)]
    );
    assert_eq!(result.sheets, vec![0]);
}

#[test]
fn a_new_sheet_is_the_size_the_parts_fill_best() {
    // Four parts of 500 × 500 fill a 1100 × 1100 sheet almost whole; a
    // 2440 × 1220 one they fill to a third.
    let items: Vec<NestItem> = (0..4).map(|_| item(500.0, 500.0, 0)).collect();
    let stocks = vec![stock(2440.0, 1220.0, None), stock(1100.0, 1100.0, None)];
    let result = nest(&items, &stocks, RULES);
    assert_eq!(result.sheets, vec![1]);
    check_layout(&items, &stocks, &result, RULES);
}

#[test]
fn a_part_with_a_concave_outline_nests() {
    // A U-shaped part beside rectangles.
    let u = NestItem {
        polygon: vec![
            [0.0, 0.0],
            [300.0, 0.0],
            [300.0, 300.0],
            [200.0, 300.0],
            [200.0, 100.0],
            [100.0, 100.0],
            [100.0, 300.0],
            [0.0, 300.0],
        ],
        ..item(300.0, 300.0, 0)
    };
    let mut items = vec![u];
    items.extend((0..6).map(|_| item(250.0, 120.0, 1)));
    let stocks = vec![stock(800.0, 600.0, None)];
    let result = nest(&items, &stocks, RULES);
    assert!(result.unplaced.is_empty());
    check_layout(&items, &stocks, &result, RULES);
}

/// A rib's outline: a cambered airfoil of 12 %, with `n` points a side,
/// near together at the nose, and a blunt tail.
fn rib(chord: f64, n: usize) -> Vec<P2> {
    let side = |x: f64, up: f64| {
        let root = 0.2969 * x.sqrt();
        let rest = x * (0.126 + x * (0.3516 + x * (0.1015 * x - 0.2843)));
        let camber = 0.08 * x * (1.0 - x);
        [
            chord * x,
            chord * (camber + up * 0.6 * (root - rest.min(root))),
        ]
    };
    let at = |i: usize| (i as f64 / n as f64).powi(2);
    let mut points: Vec<P2> = (0..=n).map(|i| side(at(i), -1.0)).collect();
    points.extend((1..=n).rev().map(|i| side(at(i), 1.0)));
    points
}

/// Only the sides near the other polygon are measured, and a place is
/// refused and taken as when all were (mitcad#7196).
#[test]
fn the_room_measured_to_near_sides_is_the_room() {
    let solid = |points: Vec<P2>| Placed::new(points, Vec::new(), 0.0);
    let still = solid(rib(240.0, 32));
    let u = solid(vec![
        [0.0, 0.0],
        [300.0, 0.0],
        [300.0, 300.0],
        [200.0, 300.0],
        [200.0, 100.0],
        [100.0, 100.0],
        [100.0, 300.0],
        [0.0, 300.0],
    ]);
    let (mut refused, mut taken) = (0, 0);
    for degrees in [0.0, 90.0, 200.0] {
        let part = solid(rotated(&rib(150.0, 25), degrees));
        for other in [&still, &u] {
            for step in 0..400 {
                // All over the other one and beside it.
                let by = [
                    f64::from(step % 20) * 25.3 - 160.0,
                    f64::from(step / 20) * 27.1 - 160.0,
                ];
                let points: Vec<P2> = part.points.iter().map(|p| moved(*p, by)).collect();
                let all = room(&points, &other.points);
                for clear in [0.0, 6.0, 30.0] {
                    let apart = part.room(by, other, clear);
                    assert_eq!(apart.is_some(), all >= clear - TOUCHING, "{by:?}: {all} mm");
                    match apart {
                        Some(_) => taken += 1,
                        None => refused += 1,
                    }
                }
                // Asked for just what there is, it is measured as it is.
                if all >= 0.0 {
                    assert_eq!(part.room(by, other, all), Some(all), "{by:?}");
                }
            }
        }
    }
    assert!(refused > 100 && taken > 100, "{refused} {taken}");
}

/// The ribs of a wing (mitcad#7196), thirty outlines of 120 points each.
#[test]
fn the_ribs_of_a_wing_nest_on_one_sheet() {
    let items: Vec<NestItem> = (0..30)
        .map(|i| NestItem {
            polygon: rib(300.0 - 5.0 * i as f64, 60),
            angles: grain_angles(None, 0.0),
            shape: i,
            holes: Vec::new(),
            margin: 0.0,
        })
        .collect();
    let stocks = vec![stock(1000.0, 600.0, None)];
    let rules = NestRules {
        spacing: 6.0,
        edge: 10.0,
    };
    let result = nest(&items, &stocks, rules);
    assert!(result.unplaced.is_empty(), "{:?}", result.unplaced);
    assert_eq!(result.sheets.len(), 1);
    check_layout(&items, &stocks, &result, rules);
}

/// Two L-shaped parts interlock (mitcad#7222): they need less length than
/// their boxes side by side do.
#[test]
fn l_shaped_parts_need_less_length_than_their_boxes() {
    let l = NestItem {
        polygon: vec![
            [0.0, 0.0],
            [300.0, 0.0],
            [300.0, 100.0],
            [100.0, 100.0],
            [100.0, 300.0],
            [0.0, 300.0],
        ],
        ..item(300.0, 300.0, 0)
    };
    let items = vec![l.clone(), l];
    // 320 high: the boxes would only go side by side, 628 long with the
    // clearances.
    let stocks = vec![stock(2000.0, 320.0, None)];
    let result = nest(&items, &stocks, RULES);
    assert!(result.unplaced.is_empty(), "{result:?}");
    assert_eq!(result.sheets, vec![0]);
    check_layout(&items, &stocks, &result, RULES);
    let right = result
        .placed
        .iter()
        .flat_map(|p| placed_polygon(&items, p))
        .map(|p| p[0])
        .fold(0.0, f64::max);
    assert!(right <= 520.0, "{right}: {result:?}");
}

/// A frame with a square hole and a small plate (mitcad#7222): the plate
/// goes into the hole, and beside the frame when the frame is given as
/// solid or the plate does not fit with its clearances.
#[test]
fn a_small_part_goes_into_the_hole_of_a_large_one() {
    let frame = NestItem {
        holes: vec![vec![
            [50.0, 50.0],
            [50.0, 250.0],
            [250.0, 250.0],
            [250.0, 50.0],
        ]],
        ..item(300.0, 300.0, 0)
    };
    let stocks = vec![stock(1000.0, 500.0, None)];
    let in_hole = |items: &[NestItem]| {
        let result = nest(items, &stocks, RULES);
        assert!(result.unplaced.is_empty(), "{result:?}");
        let boxes: Vec<(P2, P2)> = result
            .placed
            .iter()
            .map(|p| bounds(&placed_polygon(items, p)))
            .collect();
        let (hole_lo, hole_hi) = (
            [boxes[0].0[0] + 50.0, boxes[0].0[1] + 50.0],
            [boxes[0].0[0] + 250.0, boxes[0].0[1] + 250.0],
        );
        let s = RULES.spacing + items[0].margin + items[1].margin - 1e-6;
        (0..2).all(|k| boxes[1].0[k] >= hole_lo[k] + s && boxes[1].1[k] <= hole_hi[k] - s)
    };
    assert!(in_hole(&[frame.clone(), item(150.0, 100.0, 1)]));
    let solid = NestItem {
        holes: Vec::new(),
        ..frame.clone()
    };
    assert!(!in_hole(&[solid, item(150.0, 100.0, 1)]));
    assert!(!in_hole(&[frame.clone(), item(190.0, 100.0, 1)]));
    // Two parts share the hole, each in its place.
    let items = vec![frame.clone(), item(80.0, 80.0, 1), item(80.0, 80.0, 1)];
    let result = nest(&items, &stocks, RULES);
    let first = bounds(&placed_polygon(&items, &result.placed[0]));
    for p in &result.placed[1..] {
        let (lo, hi) = bounds(&placed_polygon(&items, p));
        assert!(
            (0..2).all(|k| lo[k] > first.0[k] && hi[k] < first.1[k]),
            "{result:?}"
        );
    }
    let boxes: Vec<_> = result.placed[1..]
        .iter()
        .map(|p| placed_polygon(&items, p))
        .collect();
    assert!(room(&boxes[0], &boxes[1]) >= RULES.spacing - 1e-6);
    // What the cut takes away counts: 184 wide clear, the plate's 180 fits
    // no more with a margin of 3 on each.
    let wide = |margin: f64| {
        let with = |item: &NestItem| NestItem {
            margin,
            ..item.clone()
        };
        in_hole(&[with(&frame), with(&item(180.0, 100.0, 1))])
    };
    assert!(wide(0.0));
    assert!(!wide(3.0));
}

/// The margins are kept apart by the spacing and from the stock's edge
/// (mitcad#7222).
#[test]
fn the_margin_of_the_cut_is_added_to_the_clearances() {
    let with = |margin: f64, shape: usize| NestItem {
        margin,
        ..item(100.0, 100.0, shape)
    };
    let items = vec![with(1.0, 0), with(4.0, 1)];
    let stocks = vec![stock(1000.0, 130.0, None)];
    let result = nest(&items, &stocks, RULES);
    let boxes: Vec<_> = result
        .placed
        .iter()
        .map(|p| bounds(&placed_polygon(&items, p)))
        .collect();
    assert!((boxes[0].0[0] - 11.0).abs() < 1e-6, "{boxes:?}");
    assert!(
        (boxes[1].0[0] - boxes[0].1[0] - 13.0).abs() < 1e-6,
        "{boxes:?}"
    );
    assert!((boxes[1].0[1] - 14.0).abs() < 1e-6, "{boxes:?}");
}

/// A nesting tells how far it has come and stops when told to
/// (mitcad#7222).
#[test]
fn a_nesting_is_watched_and_stopped() {
    let items: Vec<NestItem> = (0..5).map(|_| item(100.0, 50.0, 0)).collect();
    let stocks = vec![stock(1000.0, 500.0, None)];
    let seen = std::cell::RefCell::new(Vec::new());
    let done = nest_watched(&items, &stocks, RULES, &|step| {
        assert_eq!(step.total, 5);
        seen.borrow_mut().push(step.done);
        true
    });
    assert_eq!(done, Some(nest(&items, &stocks, RULES)));
    let mut seen = seen.into_inner();
    seen.dedup();
    assert_eq!(seen, vec![0, 1, 2, 3, 4, 5]);
    assert_eq!(
        nest_watched(&items, &stocks, RULES, &|step| step.done < 3),
        None
    );
}

/// A part added by hand: from the top left, clear of what is there
/// (mitcad#7222: the one packing engine).
#[test]
fn a_free_place_is_the_highest_then_leftmost() {
    let rules = NestRules {
        spacing: 5.0,
        edge: 5.0,
    };
    let contour = rect(600.0, 300.0);
    let plate = item(100.0, 60.0, 0);
    let first = free_place(&contour, &[], &plate, rules).expect("room");
    assert!((first[0] - 5.0).abs() < 1e-6 && (first[1] - 235.0).abs() < 1e-6);
    let lying = NestItem {
        polygon: plate
            .polygon
            .iter()
            .map(|p| [p[0] + first[0], p[1] + first[1]])
            .collect(),
        ..plate.clone()
    };
    let second = free_place(&contour, &[lying], &plate, rules).expect("room");
    assert!((second[0] - 110.0).abs() < 1e-6 && (second[1] - 235.0).abs() < 1e-6);
    assert_eq!(
        free_place(&contour, &[], &item(700.0, 60.0, 0), rules),
        None
    );
}

#[test]
fn a_polygon_lies_in_a_contour_up_to_its_edge() {
    let l = l_offcut().contour;
    let moved = |by: P2| -> Vec<P2> {
        rect(200.0, 200.0)
            .iter()
            .map(|p| [p[0] + by[0], p[1] + by[1]])
            .collect()
    };
    assert!(lies_in(&l, &moved([0.0, 0.0])));
    assert!(lies_in(&l, &moved([800.0, 200.0])));
    assert!(!lies_in(&l, &moved([300.0, 300.0])));
    assert!(!lies_in(&l, &moved([500.0, 500.0])));
}

fn page_sheet(n: usize, parts: usize) -> PageSheet {
    let id = format!("S{n:02}");
    PageSheet {
        title: format!("Job {id}"),
        info: "Stock 2440 × 1220 × 18 mm, grain along the width".to_owned(),
        stock: rect(2440.0, 1220.0),
        parts: (0..parts)
            .map(|k| {
                let small = k == 0;
                let (w, h) = if small { (40.0, 30.0) } else { (700.0, 400.0) };
                let x = 10.0 + 720.0 * (k as f64);
                PagePart {
                    key: format!("{id}-{}", k + 1),
                    // Duplicate names: told apart by their keys.
                    name: "Shelf".to_owned(),
                    size: format!("{w} × {h} × 18 mm"),
                    loops: vec![rect(w, h).iter().map(|p| [p[0] + x, p[1] + 10.0]).collect()],
                }
            })
            .collect(),
    }
}

fn texts(group: &Group) -> Vec<String> {
    group
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn every_sheet_is_a_page_with_every_part_keyed() {
    let sheets: Vec<PageSheet> = (1..=57).map(|n| page_sheet(n, 3)).collect();
    let pages = pdf_pages(&sheets);
    assert_eq!(pages.len(), 57);
    for (n, page) in pages.iter().enumerate() {
        let id = format!("S{:02}", n + 1);
        assert_eq!(page.title, format!("Job {id}"));
        let head: Vec<String> = page.groups_of("title-block").flat_map(texts).collect();
        assert!(head.contains(&format!("Job {id}")));
        assert!(head.contains(&format!("Page {} of 57", n + 1)));
        // The list names every key once, with its name and size.
        let list: Vec<String> = page.groups_of("parts-list").flat_map(texts).collect();
        for k in 1..=3 {
            let key = format!("{id}-{k}");
            assert_eq!(list.iter().filter(|t| **t == key).count(), 1);
        }
        // The small part shows its key alone; the large ones their key,
        // name and size.
        let small: Vec<String> = page
            .groups
            .iter()
            .filter(|g| g.id.as_deref() == Some(&format!("{id}-1-label")))
            .flat_map(texts)
            .collect();
        assert_eq!(small, vec![format!("{id}-1")]);
        let large: Vec<String> = page
            .groups
            .iter()
            .filter(|g| g.id.as_deref() == Some(&format!("{id}-2-label")))
            .flat_map(texts)
            .collect();
        assert_eq!(
            large,
            vec![
                format!("{id}-2"),
                "Shelf".to_owned(),
                "700 × 400 × 18 mm".to_owned()
            ]
        );
    }
    // The document writes a page per sheet.
    let pdf = String::from_utf8_lossy(&crate::pdf::write(&pages, "Job")).into_owned();
    assert!(pdf.contains("/Count 57 >>"));
    assert_eq!(pdf.matches("/Type /Page /Parent").count(), 57);
}
