// SPDX-License-Identifier: MIT
//! A generated DXF drawing of any size (mitcad#4736): the test drawing of
//! a hundred thousand entities the drafting view's acceptance case reads
//! (mitcad#4737) when the corpus has none that size.

use std::fmt::Write as _;

/// An ASCII DXF drawing in millimetres of `count` entities in its model
/// space: floor-plan-like rooms of lines, arcs, circles, polylines with
/// bulges and widths, texts and references to a block, on three layers,
/// the same text for the same count.
pub fn sample_drawing(count: usize) -> String {
    let mut out = String::with_capacity(count * 120 + 2048);
    let mut g = |code: i32, value: &str| {
        let _ = writeln!(out, "{code}\n{value}");
    };
    g(0, "SECTION");
    g(2, "HEADER");
    g(9, "$INSUNITS");
    g(70, "4");
    g(0, "ENDSEC");
    g(0, "SECTION");
    g(2, "TABLES");
    g(0, "TABLE");
    g(2, "LAYER");
    for (name, color) in [("Walls", "7"), ("Doors", "3"), ("Text", "1")] {
        g(0, "LAYER");
        g(2, name);
        g(70, "0");
        g(62, color);
        g(6, "Continuous");
    }
    g(0, "ENDTAB");
    g(0, "ENDSEC");
    g(0, "SECTION");
    g(2, "BLOCKS");
    g(0, "BLOCK");
    g(8, "0");
    g(2, "Door");
    g(70, "0");
    for (code, value) in [(10, "0"), (20, "0"), (30, "0")] {
        g(code, value);
    }
    for entity in [
        "0|LINE|8|Doors|10|0|20|0|11|0|21|900",
        "0|ARC|8|Doors|10|0|20|0|40|900|50|0|51|90",
    ] {
        groups(&mut g, entity);
    }
    g(0, "ENDBLK");
    g(0, "ENDSEC");
    g(0, "SECTION");
    g(2, "ENTITIES");
    // Rooms of 5 m on a square grid, eight entities each.
    let side = ((count as f64 / 8.0).sqrt().ceil() as usize).max(1);
    for i in 0..count {
        let room = i / 8;
        let x = (room % side) as f64 * 5000.0;
        let y = (room / side) as f64 * 5000.0;
        let p = |dx: f64, dy: f64| [format!("{}", x + dx), format!("{}", y + dy)];
        match i % 8 {
            0 | 1 => {
                // Two walls.
                let [x0, y0] = p(0.0, 0.0);
                let [x1, y1] = if i % 8 == 0 {
                    p(5000.0, 0.0)
                } else {
                    p(0.0, 5000.0)
                };
                let line = format!("0|LINE|8|Walls|10|{x0}|20|{y0}|11|{x1}|21|{y1}");
                groups(&mut g, &line);
            }
            2 => {
                let [cx, cy] = p(2500.0, 2500.0);
                groups(&mut g, &format!("0|CIRCLE|8|Walls|10|{cx}|20|{cy}|40|300"));
            }
            3 => {
                let [cx, cy] = p(4000.0, 4000.0);
                groups(
                    &mut g,
                    &format!("0|ARC|8|Walls|10|{cx}|20|{cy}|40|600|50|180|51|270"),
                );
            }
            4 => {
                let [ax, ay] = p(500.0, 500.0);
                let [bx, by] = p(1500.0, 500.0);
                let [cx, cy] = p(1500.0, 1500.0);
                groups(
                    &mut g,
                    &format!(
                        "0|LWPOLYLINE|8|Walls|90|3|70|1|10|{ax}|20|{ay}|40|20|41|40|10|{bx}|20|{by}|42|0.5|10|{cx}|20|{cy}"
                    ),
                );
            }
            5 => {
                let [tx, ty] = p(200.0, 4700.0);
                groups(
                    &mut g,
                    &format!("0|TEXT|8|Text|10|{tx}|20|{ty}|40|150|1|Room {room}"),
                );
            }
            6 => {
                let [dx, dy] = p(5000.0, 2000.0);
                groups(
                    &mut g,
                    &format!("0|INSERT|8|Doors|2|Door|10|{dx}|20|{dy}|50|90"),
                );
            }
            _ => {
                let [ax, ay] = p(3000.0, 200.0);
                let [bx, by] = p(4800.0, 200.0);
                groups(
                    &mut g,
                    &format!("0|LINE|8|Walls|10|{ax}|20|{ay}|11|{bx}|21|{by}"),
                );
            }
        }
    }
    g(0, "ENDSEC");
    g(0, "EOF");
    out
}

/// Writes `code|value|code|value…`.
fn groups(g: &mut impl FnMut(i32, &str), text: &str) {
    let mut parts = text.split('|');
    while let (Some(code), Some(value)) = (parts.next(), parts.next()) {
        g(code.parse().unwrap_or(999), value);
    }
}
