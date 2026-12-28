// SPDX-License-Identifier: MIT
//! Decoding, edges, outlines, middle lines, the live wire and corridors on
//! synthetic images (mitcad#2674): a square, a circle, a frame drawn with
//! a thin pen.

use crate::corridor::{Found, follow};
use crate::edges;
use crate::grey::Grey;
use crate::outline::{dark_ink, otsu, outlines};
use crate::path::Path;
use crate::trace::{Detect, Region, TraceInput, TraceOptions, trace};

/// An image of `w × h` pixels: ink where `inside` holds, white paper
/// elsewhere, each pixel the share of its area covered (4 × 4 samples).
pub(crate) fn render(w: usize, h: usize, inside: &dyn Fn(f64, f64) -> bool) -> Grey {
    let mut values = vec![1.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut covered = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f64 + (sx as f64 + 0.5) / 4.0;
                    let py = y as f64 + (sy as f64 + 0.5) / 4.0;
                    covered += usize::from(inside(px, py));
                }
            }
            values[y * w + x] = 1.0 - covered as f32 / 16.0;
        }
    }
    Grey {
        width: w,
        height: h,
        values,
    }
}

fn square(x: f64, y: f64) -> bool {
    (20.0..60.0).contains(&x) && (20.0..60.0).contains(&y)
}

/// The distance of `p` from the square's sides.
fn from_square(p: [f64; 2]) -> f64 {
    let dx = (p[0] - 40.0).abs() - 20.0;
    let dy = (p[1] - 40.0).abs() - 20.0;
    if dx > 0.0 || dy > 0.0 {
        dx.max(0.0).hypot(dy.max(0.0))
    } else {
        -dx.max(dy)
    }
}

fn circle(x: f64, y: f64) -> bool {
    (x - 40.0).hypot(y - 40.0) < 25.0
}

/// A rectangular frame drawn with a pen 3 pixels wide, its middle line
/// from (20, 20) to (100, 60).
fn frame(x: f64, y: f64) -> bool {
    let near_x = (18.5..=101.5).contains(&x);
    let near_y = (18.5..=61.5).contains(&y);
    let on_side = (x - 20.0).abs() <= 1.5 || (x - 100.0).abs() <= 1.5;
    let on_top = (y - 20.0).abs() <= 1.5 || (y - 60.0).abs() <= 1.5;
    (on_side && near_y) || (on_top && near_x)
}

/// The distance from the frame's middle lines; 0 within 3 pixels of its
/// corners, which the middle lines round (the fit makes them sharp again).
fn from_frame(p: [f64; 2]) -> f64 {
    let sides = (p[0] - 20.0).abs().min((p[0] - 100.0).abs());
    let tops = (p[1] - 20.0).abs().min((p[1] - 60.0).abs());
    if sides < 3.0 && tops < 3.0 {
        return 0.0;
    }
    sides.min(tops)
}

fn worst(paths: &[Path], distance: &dyn Fn([f64; 2]) -> f64) -> f64 {
    paths
        .iter()
        .flat_map(|p| &p.points)
        .map(|p| distance(*p))
        .fold(0.0, f64::max)
}

#[test]
fn a_square_s_outline_is_one_loop_on_its_sides() {
    let grey = render(80, 80, &square);
    let level = otsu(&grey);
    assert!((0.1..0.9).contains(&level), "{level}");
    assert!(dark_ink(&grey, level));
    let loops = outlines(&grey, level, true);
    assert_eq!(loops.len(), 1);
    assert!(loops[0].closed);
    let off = worst(&loops, &from_square);
    assert!(off < 0.2, "{off}");
    assert!(
        (loops[0].length() - 160.0).abs() < 3.0,
        "{}",
        loops[0].length()
    );
}

#[test]
fn a_circle_s_outline_keeps_its_radius() {
    let grey = render(80, 80, &circle);
    let loops = outlines(&grey, otsu(&grey), true);
    assert_eq!(loops.len(), 1);
    // Marching squares between the coverage of the pixels: within a fifth
    // of a pixel where the outline curves (as on the square's sides).
    let off = worst(&loops, &|p| ((p[0] - 40.0).hypot(p[1] - 40.0) - 25.0).abs());
    assert!(off < 0.2, "{off}");
}

#[test]
fn a_light_drawing_on_a_dark_ground_is_outlined_too() {
    let mut grey = render(80, 80, &square);
    for v in &mut grey.values {
        *v = 1.0 - *v;
    }
    let level = otsu(&grey);
    assert!(!dark_ink(&grey, level));
    let loops = outlines(&grey, level, false);
    assert_eq!(loops.len(), 1);
    assert!(worst(&loops, &from_square) < 0.2);
}

#[test]
fn ink_off_the_image_is_closed_along_its_border() {
    let grey = render(40, 40, &|x, y| x < 10.0 && y < 20.0);
    let loops = outlines(&grey, otsu(&grey), true);
    assert_eq!(loops.len(), 1);
    assert!(loops[0].points.iter().all(|p| p[0] >= 0.0 && p[1] >= 0.0));
}

#[test]
fn edges_lie_on_the_square_s_sides() {
    let grey = render(80, 80, &square);
    let found = edges::detect(&grey, 0.5);
    let paths = edges::paths(&found);
    assert!(!paths.is_empty());
    let off = worst(&paths, &from_square);
    assert!(off < 1.0, "{off}");
    // Low contrast is no edge at the least sensitivity.
    let mut faint = grey.clone();
    for v in &mut faint.values {
        *v = 0.9 + 0.1 * *v;
    }
    let none = edges::detect(&faint, 0.0);
    assert!(none.edge.iter().all(|e| !*e));
    let some = edges::detect(&faint, 1.0);
    assert!(some.edge.iter().any(|e| *e));
}

#[test]
fn a_thin_pen_s_frame_gives_its_middle_lines() {
    let grey = render(120, 80, &frame);
    let traced = trace(&grey, &TraceInput::Whole, &TraceOptions::default()).expect("traced");
    assert_eq!(traced.detected, Some(Detect::Centerline));
    assert!(!traced.paths.is_empty());
    let off = worst(&traced.paths, &from_frame);
    assert!(off < 0.8, "{off}");
    let length: f64 = traced.paths.iter().map(Path::length).sum();
    assert!((length - 240.0).abs() < 12.0, "{length}");
    // A filled square is outlined.
    let grey = render(80, 80, &square);
    let traced = trace(&grey, &TraceInput::Whole, &TraceOptions::default()).expect("traced");
    assert_eq!(traced.detected, Some(Detect::Outline));
    assert_eq!(traced.paths.len(), 1);
}

#[test]
fn small_specks_are_left_out() {
    let grey = render(80, 80, &|x, y| {
        square(x, y) || (x - 5.0).hypot(y - 5.0) < 2.0
    });
    let options = TraceOptions {
        detect: Detect::Outline,
        least_size: 8.0,
        ..TraceOptions::default()
    };
    let traced = trace(&grey, &TraceInput::Whole, &options).expect("traced");
    assert_eq!(traced.paths.len(), 1);
    assert_eq!(traced.left_out, 1);
}

#[test]
fn a_region_keeps_what_lies_inside_it() {
    let grey = render(80, 80, &|x, y| {
        square(x, y) || circle_at(x, y, [10.0, 70.0], 5.0)
    });
    let options = TraceOptions {
        detect: Detect::Outline,
        least_size: 2.0,
        ..TraceOptions::default()
    };
    // The left half of the square, not the small circle.
    let region = Region::Box([[10.0, 10.0], [40.0, 62.0]]);
    let traced = trace(&grey, &TraceInput::Region(region), &options).expect("traced");
    assert_eq!(traced.paths.len(), 1);
    let path = &traced.paths[0];
    assert!(!path.closed);
    assert!(path.points.iter().all(|p| p[0] <= 40.5));
    assert!(worst(&traced.paths, &from_square) < 0.2);
    // A box round the circle only: its loop, closed.
    let region = Region::Box([[2.0, 62.0], [18.0, 78.0]]);
    let traced = trace(&grey, &TraceInput::Region(region), &options).expect("traced");
    assert_eq!(traced.paths.len(), 1);
    assert!(traced.paths[0].closed);
    // A painted region.
    let region = Region::Strokes {
        lines: vec![vec![[20.0, 25.0], [20.0, 55.0]]],
        width: 6.0,
    };
    let traced = trace(&grey, &TraceInput::Region(region), &options).expect("traced");
    assert_eq!(traced.paths.len(), 1);
    assert!(
        traced.paths[0]
            .points
            .iter()
            .all(|p| (p[0] - 20.0).abs() < 0.5)
    );
}

fn circle_at(x: f64, y: f64, c: [f64; 2], r: f64) -> bool {
    (x - c[0]).hypot(y - c[1]) < r
}

#[test]
fn the_magnetic_path_follows_the_edge_between_the_points() {
    let grey = render(80, 80, &square);
    // Clicks a little off the corners: the path keeps to the sides.
    let input = TraceInput::Magnetic {
        points: vec![[21.0, 18.5], [61.0, 21.0], [59.0, 61.5]],
        closed: false,
    };
    let traced = trace(&grey, &input, &TraceOptions::default()).expect("traced");
    assert_eq!(traced.paths.len(), 1);
    let path = &traced.paths[0];
    assert!(!path.closed);
    let off = worst(&traced.paths, &from_square);
    assert!(off < 1.2, "{off}");
    assert!(path.length() > 70.0, "{}", path.length());
    // Closed through four points: round the whole square.
    let input = TraceInput::Magnetic {
        points: vec![[20.0, 20.0], [60.0, 20.0], [60.0, 60.0], [20.0, 60.0]],
        closed: true,
    };
    let traced = trace(&grey, &input, &TraceOptions::default()).expect("traced");
    assert!(traced.paths[0].closed);
    assert!((traced.paths[0].length() - 160.0).abs() < 10.0);
}

#[test]
fn a_corridor_finds_the_edge_or_the_stroke_inside_it() {
    let grey = render(80, 80, &square);
    let found = edges::detect(&grey, 0.5);
    // Along the square's left side.
    let line = [[20.0, 25.0], [21.0, 40.0], [19.0, 55.0]];
    match follow(&grey, &found, &line, 10.0).expect("found") {
        Found::Edge(path) => {
            assert!(
                path.points.iter().all(|p| (p[0] - 20.0).abs() < 0.8),
                "{path:?}"
            );
            assert!(path.length() > 25.0);
        }
        other => panic!("{other:?}"),
    }
    // The thin pen's frame: its stroke's middle.
    let grey = render(120, 80, &frame);
    let found = edges::detect(&grey, 0.5);
    let line = [[30.0, 21.0], [60.0, 19.0], [90.0, 20.5]];
    match follow(&grey, &found, &line, 14.0).expect("found") {
        Found::Stroke(path) => {
            assert!(
                path.points.iter().all(|p| (p[1] - 20.0).abs() < 0.8),
                "{path:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    // Plain paper: nothing.
    let blank = Grey::filled(60, 60, 1.0);
    let found = edges::detect(&blank, 0.5);
    let line = [[10.0, 10.0], [50.0, 50.0]];
    assert!(follow(&blank, &found, &line, 8.0).is_err());
}

// Decoding.

/// A PNG file of these rows (colour type and depth given), without CRCs
/// (not checked).
fn png(width: u32, height: u32, colour: u8, depth: u8, rows: &[Vec<u8>]) -> Vec<u8> {
    let mut raw = Vec::new();
    for row in rows {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let data = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out.extend_from_slice(&[0; 4]);
    };
    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[depth, colour, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &data);
    chunk(b"IEND", &[]);
    out
}

#[test]
fn png_files_decode_to_their_brightness() {
    let grey = png(3, 2, 0, 8, &[vec![0, 128, 255], vec![255, 0, 64]]);
    let decoded = crate::decode("png", &grey).expect("decoded");
    assert_eq!((decoded.width, decoded.height), (3, 2));
    assert!((decoded.values[1] - 128.0 / 255.0).abs() < 1e-3);
    assert!((decoded.values[5] - 64.0 / 255.0).abs() < 1e-3);
    // RGBA: a transparent black pixel is paper.
    let rgba = png(2, 1, 6, 8, &[vec![255, 0, 0, 255, 0, 0, 0, 0]]);
    let decoded = crate::decode("png", &rgba).expect("decoded");
    assert!((decoded.values[0] - 0.299).abs() < 1e-3);
    assert!((decoded.values[1] - 1.0).abs() < 1e-6);
    // 1 bit a pixel.
    let bits = png(4, 1, 0, 1, &[vec![0b1010_0000]]);
    let decoded = crate::decode("png", &bits).expect("decoded");
    assert_eq!(decoded.values, vec![1.0, 0.0, 1.0, 0.0]);
    assert!(crate::decode("png", b"no png").is_err());
}

#[test]
fn bmp_files_decode_bottom_up_and_top_down() {
    // 2 × 2, 24 bits, bottom-up: the bottom row first (black, white),
    // then the top (red, blue); rows padded to 4 bytes.
    let mut file = b"BM".to_vec();
    let pixels: Vec<u8> = vec![
        0, 0, 0, 255, 255, 255, 0, 0, // bottom
        0, 0, 255, 255, 0, 0, 0, 0, // top
    ];
    let size = 14 + 40 + pixels.len();
    file.extend_from_slice(&(size as u32).to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&54u32.to_le_bytes());
    file.extend_from_slice(&40u32.to_le_bytes());
    file.extend_from_slice(&2i32.to_le_bytes());
    file.extend_from_slice(&2i32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&24u16.to_le_bytes());
    file.extend_from_slice(&[0; 24]);
    file.extend_from_slice(&pixels);
    let decoded = crate::decode("bmp", &file).expect("decoded");
    assert_eq!((decoded.width, decoded.height), (2, 2));
    assert!(
        (decoded.values[0] - 0.299).abs() < 1e-3,
        "{:?}",
        decoded.values
    );
    assert!((decoded.values[1] - 0.114).abs() < 1e-3);
    assert!(decoded.values[2].abs() < 1e-6);
    assert!((decoded.values[3] - 1.0).abs() < 1e-6);
}

/// A grey baseline JPEG file of flat 8 × 8 blocks (only DC coefficients,
/// every quantizer 1), the blocks' values row by row.
fn flat_jpeg(blocks_across: usize, values: &[u8]) -> Vec<u8> {
    let blocks_down = values.len() / blocks_across;
    let mut out = vec![0xff, 0xd8];
    let mut segment = |marker: u8, body: &[u8]| {
        out.extend_from_slice(&[0xff, marker]);
        out.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(body);
    };
    let mut dqt = vec![0u8];
    dqt.extend_from_slice(&[1; 64]);
    segment(0xdb, &dqt);
    let (w, h) = ((blocks_across * 8) as u16, (blocks_down * 8) as u16);
    let mut sof = vec![8];
    sof.extend_from_slice(&h.to_be_bytes());
    sof.extend_from_slice(&w.to_be_bytes());
    sof.extend_from_slice(&[1, 1, 0x11, 0]);
    segment(0xc0, &sof);
    // DC: categories 0 to 11, four bits each (codes 0000 to 1011).
    let mut dc = vec![0x00];
    let mut counts = [0u8; 16];
    counts[3] = 12;
    dc.extend_from_slice(&counts);
    dc.extend(0..12u8);
    segment(0xc4, &dc);
    // AC: only the end of block, code 0.
    let mut ac = vec![0x10];
    let mut counts = [0u8; 16];
    counts[0] = 1;
    ac.extend_from_slice(&counts);
    ac.push(0);
    segment(0xc4, &ac);
    segment(0xda, &[1, 1, 0x00, 0, 63, 0]);
    // The entropy-coded data.
    let mut bits: Vec<bool> = Vec::new();
    let push = |value: u32, count: u32, bits: &mut Vec<bool>| {
        for k in (0..count).rev() {
            bits.push((value >> k) & 1 == 1);
        }
    };
    let mut previous = 0i32;
    for &v in values {
        let dc_value = 8 * (i32::from(v) - 128);
        let diff = dc_value - previous;
        previous = dc_value;
        let category = if diff == 0 {
            0
        } else {
            32 - diff.unsigned_abs().leading_zeros()
        };
        push(category, 4, &mut bits);
        if category > 0 {
            let coded = if diff < 0 {
                (diff + (1 << category) - 1) as u32
            } else {
                diff as u32
            };
            push(coded, category, &mut bits);
        }
        // The end of block.
        push(0, 1, &mut bits);
    }
    while !bits.len().is_multiple_of(8) {
        bits.push(true);
    }
    for byte in bits.chunks(8) {
        let b = byte
            .iter()
            .fold(0u8, |acc, bit| (acc << 1) | u8::from(*bit));
        out.push(b);
        if b == 0xff {
            out.push(0);
        }
    }
    out.extend_from_slice(&[0xff, 0xd9]);
    out
}

#[test]
fn a_baseline_jpeg_decodes_its_blocks() {
    let file = flat_jpeg(2, &[0, 255, 128, 64]);
    let decoded = crate::decode("jpeg", &file).expect("decoded");
    assert_eq!((decoded.width, decoded.height), (16, 16));
    let at = |x: usize, y: usize| decoded.values[y * 16 + x];
    assert!(at(3, 3) < 0.01);
    assert!(at(12, 3) > 0.99);
    assert!((at(3, 12) - 128.0 / 255.0).abs() < 0.01);
    assert!((at(12, 12) - 64.0 / 255.0).abs() < 0.01);
}

/// A photograph's JPEG (a chipboard texture of the repository: much
/// detail, 4:2:0 colour) decodes to plausible brightness that is not
/// blocky: neighbouring pixels across the 8 × 8 blocks' borders differ about
/// as much as inside the blocks (lost or misread AC coefficients make the
/// borders stand out, a misread stream makes noise everywhere).
#[test]
fn a_photograph_s_jpeg_decodes() {
    let bytes = include_bytes!("../../model-base/textures/panel_chipboard-color.jpg");
    let decoded = crate::decode("jpeg", bytes).expect("decoded");
    assert_eq!((decoded.width, decoded.height), (1024, 1024));
    let mean = decoded.values.iter().sum::<f32>() / decoded.values.len() as f32;
    let lo = decoded.values.iter().copied().fold(1.0f32, f32::min);
    let hi = decoded.values.iter().copied().fold(0.0f32, f32::max);
    let (mut inside, mut across) = ((0.0f64, 0usize), (0.0f64, 0usize));
    for y in 0..decoded.height {
        for x in 0..decoded.width - 1 {
            let d = f64::from((decoded.at(x + 1, y) - decoded.at(x, y)).abs());
            let sum = if x % 8 == 7 { &mut across } else { &mut inside };
            sum.0 += d;
            sum.1 += 1;
        }
    }
    let inside = inside.0 / inside.1 as f64;
    let across = across.0 / across.1 as f64;
    let seen = format!("mean {mean}, range {lo}..{hi}, steps inside {inside}, across {across}");
    assert!((0.1..0.95).contains(&mean), "{seen}");
    assert!(hi - lo > 0.2, "{seen}");
    assert!(inside < 0.15, "{seen}");
    assert!(across < 1.5 * inside + 0.005, "{seen}");
}

#[test]
fn formats_the_tracer_does_not_read_are_named() {
    assert!(crate::decode("webp", &[]).unwrap_err().contains("WebP"));
    assert!(crate::decode("heif", &[]).unwrap_err().contains("HEIF"));
}

/// One picture (40 × 24 pixels, 4:2:0 colour, made for this test) stored
/// as a baseline and as a progressive JPEG with the same coefficients: hex.
const BASELINE: &[&str] = &[
    "ffd8ffdb0043000d090a0b0a080d0b0a0b0e0e0d0f13201513121213271c1e17202e2931302e292d2c333a4a3e",
    "333646372c2d405741464c4e525352323e5a615a50604a51524fffdb0043010e0e0e131113261515264f352d35",
    "4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f",
    "4f4f4f4f4fffc00011080018002803012200021101031101ffc400160001010100000000000000000000000000",
    "010002ffc4001a100003010101010000000000000000000000112101123222ffc4001901000203010000000000",
    "00000000000000010300020405ffc4002511000103030303050000000000000000000100020321314112324204",
    "11712233516181ffda000c03010002110311003f001b839f20951f473c77fdc277aee7dce3e149dd17d406a0ae",
    "68d1f56ca14e3b4ef4e6f3081754860d7c6ca779c523db8f0b2dc1f24465693a4bb210d6e31ba6e4da02a4ee0b",
    "ea110e142d1f2ac400e8da2d25d2f99a44412f2d25a30b34bd4c9148e8db66d02fffd9",
];
const PROGRESSIVE: &[&str] = &[
    "ffd8ffdb0043000d090a0b0a080d0b0a0b0e0e0d0f13201513121213271c1e17202e2931302e292d2c333a4a3e",
    "333646372c2d405741464c4e525352323e5a615a50604a51524fffdb0043010e0e0e131113261515264f352d35",
    "4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f",
    "4f4f4f4f4fffc20011080018002803012200021101031101ffc400150001010000000000000000000000000000",
    "0001ffc4001801000301010000000000000000000000000001020304ffda000c03010002100310000001965e7b",
    "0a55144a6405ba1e5fffc40014100100000000000000000000000000000030ffda00080101000105027fffc400",
    "2111000103010900000000000000000000000200014131031112212242527182ffda0008010301013f01cfd42e",
    "a92b5eda2bdf0b9cb2916e48ad0849c5a17fffc4001b1100020105000000000000000000000000001121011031",
    "4151ffda0008010201013f01b4e8a619c1a83fffc40014100100000000000000000000000000000030ffda0008",
    "010100063f027fffc400161001010100000000000000000000000000310010ffda0008010100013f218c631c27",
    "0c62ffda000c03010002000300000010a173e2781fffc4001c1100020202030000000000000000000000000121",
    "3111715161e1ffda0008010301013f10e6fc08d872b1a3466e8098d248558ad0823fffc4001c11010002020301",
    "00000000000000000000010041118121315161ffda0008010201013f1033ba87ceae1aa272b10e11ec5a454fff",
    "c400191000020301000000000000000000000000001101213110ffda0008010100013f106e8809dc8f044e04af",
    "86a85a1686eb84ee0781e24fffd9",
];

fn bytes_of(hex: &[&str]) -> Vec<u8> {
    let digits = hex.concat();
    (0..digits.len() / 2)
        .map(|i| u8::from_str_radix(&digits[2 * i..2 * i + 2], 16).expect("hex"))
        .collect()
}

/// A progressive JPEG (mitcad#6169: spectral selection and successive
/// approximation, ten scans) decodes to the pixels of the baseline file
/// with its coefficients.
#[test]
fn a_progressive_jpeg_decodes_as_its_baseline() {
    let baseline = crate::decode("jpeg", &bytes_of(BASELINE)).expect("decoded");
    let file = bytes_of(PROGRESSIVE);
    let progressive = crate::decode("jpeg", &file).expect("decoded");
    assert_eq!((progressive.width, progressive.height), (40, 24));
    assert_eq!(baseline.values.len(), progressive.values.len());
    for (a, b) in baseline.values.iter().zip(&progressive.values) {
        assert!((a - b).abs() < 1e-4, "{a} {b}");
    }
    // Cut short anywhere it is refused or decoded, and never a panic.
    for end in 0..file.len() {
        let _ = crate::decode("jpeg", &file[..end]);
    }
}

// Colours (mitcad#7204).

#[test]
fn png_and_bmp_files_decode_to_their_colours() {
    let rgba = png(2, 1, 6, 8, &[vec![255, 0, 0, 255, 10, 20, 30, 40]]);
    let decoded = crate::decode_rgba("png", &rgba).expect("decoded");
    assert_eq!((decoded.width, decoded.height), (2, 1));
    assert_eq!(decoded.pixels, [[255, 0, 0, 255], [10, 20, 30, 40]]);
    let rgb = png(2, 1, 2, 8, &[vec![1, 2, 3, 200, 100, 50]]);
    let decoded = crate::decode_rgba("png", &rgb).expect("decoded");
    assert_eq!(decoded.pixels, [[1, 2, 3, 255], [200, 100, 50, 255]]);
    let grey = png(2, 1, 4, 8, &[vec![7, 255, 9, 0]]);
    let decoded = crate::decode_rgba("png", &grey).expect("decoded");
    assert_eq!(decoded.pixels, [[7, 7, 7, 255], [9, 9, 9, 0]]);
    let deep = png(1, 1, 2, 16, &[vec![0xff, 0xff, 0x80, 0x80, 0, 0]]);
    let decoded = crate::decode_rgba("png", &deep).expect("decoded");
    assert_eq!(decoded.pixels, [[255, 128, 0, 255]]);

    // 1 x 1, 24 bits: blue, green, red.
    let mut file = b"BM".to_vec();
    file.extend_from_slice(&58u32.to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&54u32.to_le_bytes());
    file.extend_from_slice(&40u32.to_le_bytes());
    file.extend_from_slice(&1i32.to_le_bytes());
    file.extend_from_slice(&1i32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&24u16.to_le_bytes());
    file.extend_from_slice(&[0; 24]);
    file.extend_from_slice(&[30, 20, 10, 0]);
    let decoded = crate::decode_rgba("bmp", &file).expect("decoded");
    assert_eq!(decoded.pixels, [[10, 20, 30, 255]]);

    for format in ["webp", "heif", "png", "bmp", "jpeg", "gif"] {
        assert!(crate::decode_rgba(format, &[]).is_err(), "{format}");
    }
}

/// A JPEG's colours: the luma of each pixel is what the tracer reads (where
/// no colour is cut off at 0 or 255), the progressive file's colours are the
/// baseline's, and a grey file is grey.
#[test]
fn jpeg_files_decode_to_their_colours() {
    let baseline = crate::decode_rgba("jpeg", &bytes_of(BASELINE)).expect("decoded");
    let grey = crate::decode("jpeg", &bytes_of(BASELINE)).expect("decoded");
    assert_eq!((baseline.width, baseline.height), (40, 24));
    let (mut compared, mut coloured) = (0, 0);
    for (p, y) in baseline.pixels.iter().zip(&grey.values) {
        assert_eq!(p[3], 255);
        let [r, g, b, _] = p.map(f32::from);
        coloured += usize::from(p[0].abs_diff(p[2]) > 20);
        if p[..3].iter().all(|c| (1..255).contains(c)) {
            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
            assert!((luma - y * 255.0).abs() < 1.0, "{p:?} {y}");
            compared += 1;
        }
    }
    assert!(compared > 100, "{compared} pixels compared");
    assert!(coloured > 0, "the picture has colours");
    let progressive = crate::decode_rgba("jpeg", &bytes_of(PROGRESSIVE)).expect("decoded");
    assert_eq!(progressive.pixels.len(), baseline.pixels.len());
    for (p, q) in progressive.pixels.iter().zip(&baseline.pixels) {
        assert!(
            p.iter().zip(q).all(|(a, b)| a.abs_diff(*b) <= 1),
            "{p:?} {q:?}"
        );
    }
    let file = bytes_of(PROGRESSIVE);
    for end in 0..file.len() {
        let _ = crate::decode_rgba("jpeg", &file[..end]);
    }
    let flat = crate::decode_rgba("jpeg", &flat_jpeg(1, &[64])).expect("decoded");
    assert!(flat.pixels.iter().all(|p| p[0] == p[1] && p[1] == p[2]));
    assert!(flat.pixels[0][0].abs_diff(64) <= 1);
}
