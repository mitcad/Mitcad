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
        polygon: rect(1100.0, 300.0),
        angles: grain_angles(Some(0.0), 90.0),
        shape: 0,
    };
    let stocks = vec![stock(1220.0, 2440.0, None)];
    let result = nest(std::slice::from_ref(&grained), &stocks, RULES);
    let p = result.placed[0];
    assert!(p.degrees == 90.0 || p.degrees == 270.0, "{}", p.degrees);
    // On a sheet 1220 wide whose grain runs along its width, a part
    // 1300 long with its grain across it fits only turned against its
    // grain, which it may not.
    let across = NestItem {
        polygon: rect(300.0, 1300.0),
        angles: grain_angles(Some(90.0), 0.0),
        shape: 0,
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
        angles: grain_angles(None, 0.0),
        shape: 0,
    };
    let mut items = vec![u];
    items.extend((0..6).map(|_| item(250.0, 120.0, 1)));
    let stocks = vec![stock(800.0, 600.0, None)];
    let result = nest(&items, &stocks, RULES);
    assert!(result.unplaced.is_empty());
    check_layout(&items, &stocks, &result, RULES);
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
