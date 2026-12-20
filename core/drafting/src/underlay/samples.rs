// SPDX-License-Identifier: MIT
//! Small image and PDF files made for the tests of images and PDF
//! underlays (mitcad#5219): a PNG file of given pixels and resolution, and
//! a one-page A4 PDF file of vectors on two layers. The drafting crate's
//! tests, the API tests and the UI tests' files are made by these, so that
//! no third-party file is needed.

use std::fmt::Write as _;

/// The CRC-32 of PNG's chunks.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for b in bytes {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    let crc = crc32(&out[start..]);
    out.extend(crc.to_be_bytes());
}

/// A PNG file of `width` by `height` RGBA pixels (`pixel(x, y)`, rows from
/// the top), with its resolution in dots per inch when given.
pub fn png(
    width: u32,
    height: u32,
    dpi: Option<f64>,
    pixel: impl Fn(u32, u32) -> [u8; 4],
) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend(width.to_be_bytes());
    ihdr.extend(height.to_be_bytes());
    // 8 bits, RGBA, deflate, no filter method, no interlace.
    ihdr.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    if let Some(dpi) = dpi {
        let per_metre = (dpi / 0.0254).round() as u32;
        let mut phys = Vec::new();
        phys.extend(per_metre.to_be_bytes());
        phys.extend(per_metre.to_be_bytes());
        phys.push(1);
        chunk(&mut out, b"pHYs", &phys);
    }
    let mut raw = Vec::with_capacity(((width * 4 + 1) * height) as usize);
    for y in 0..height {
        raw.push(0);
        for x in 0..width {
            raw.extend(pixel(x, y));
        }
    }
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
    chunk(&mut out, b"IDAT", &packed);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Millimetres in PDF points.
fn pt(mm: f64) -> String {
    format!("{:.3}", mm * 72.0 / 25.4)
}

/// A one-page A4 PDF file (210 by 297 mm, upright) with two layers: on
/// `Walls` a blue line from (20, 20) to (190, 20) mm, on `Notes` a red
/// square of 100 mm with its lower left corner at (20, 50) mm and a circle
/// of radius 10 mm at (150, 150) mm; on no layer a black filled square of
/// 20 mm at (120, 120) mm. Uncompressed, with a cross-reference table.
pub fn pdf() -> Vec<u8> {
    let mut content = String::new();
    let _ = writeln!(
        content,
        "/OC /oc1 BDC 0 0 1 RG 1 w {} {} m {} {} l S EMC",
        pt(20.0),
        pt(20.0),
        pt(190.0),
        pt(20.0)
    );
    let _ = writeln!(
        content,
        "/OC /oc2 BDC 1 0 0 RG {} {} {} {} re S",
        pt(20.0),
        pt(50.0),
        pt(100.0),
        pt(100.0)
    );
    // A circle of four Bézier quarters.
    let (cx, cy, r) = (150.0, 150.0, 10.0);
    let k = 0.552_284_75 * r;
    let _ = writeln!(content, "{} {} m", pt(cx + r), pt(cy));
    for (a, b, c) in [
        ((cx + r, cy + k), (cx + k, cy + r), (cx, cy + r)),
        ((cx - k, cy + r), (cx - r, cy + k), (cx - r, cy)),
        ((cx - r, cy - k), (cx - k, cy - r), (cx, cy - r)),
        ((cx + k, cy - r), (cx + r, cy - k), (cx + r, cy)),
    ] {
        let _ = writeln!(
            content,
            "{} {} {} {} {} {} c",
            pt(a.0),
            pt(a.1),
            pt(b.0),
            pt(b.1),
            pt(c.0),
            pt(c.1)
        );
    }
    let _ = writeln!(content, "h S EMC");
    let _ = writeln!(
        content,
        "0 g {} {} {} {} re f",
        pt(120.0),
        pt(120.0),
        pt(20.0),
        pt(20.0)
    );
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R 6 0 R] \
         /D << /Order [5 0 R 6 0 R] /OFF [] >> >> >>"
            .to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] \
             /Resources << /Properties << /oc1 5 0 R /oc2 6 0 R >> >> /Contents 4 0 R >>",
            pt(210.0),
            pt(297.0)
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}endstream",
            content.len()
        ),
        "<< /Type /OCG /Name (Walls) >>".to_string(),
        "<< /Type /OCG /Name (Notes) >>".to_string(),
    ];
    let mut out = String::from("%PDF-1.5\n");
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        let _ = write!(out, "{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let xref = out.len();
    let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for at in offsets {
        let _ = writeln!(out, "{at:010} 00000 n ");
    }
    let _ = write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.into_bytes()
}

/// An object of [`pdf_page`]'s file: a dictionary's text, or a stream's
/// dictionary entries (without `/Length`) and bytes.
pub enum Object {
    Dict(String),
    Stream(String, Vec<u8>),
}

/// A one-page A4 PDF file (mitcad#5319) of `content` with `resources` as
/// its page's resource dictionary's entries and `objects` after the
/// page's (the first is object 5: the catalog is 1, the page tree 2, the
/// page 3 and its content 4). Uncompressed, with a cross-reference table.
pub fn pdf_page(content: &[u8], resources: &str, objects: &[Object]) -> Vec<u8> {
    let mut list: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << {resources} >> /Contents 4 0 R >>",
            pt(210.0),
            pt(297.0)
        )
        .into_bytes(),
    ];
    let stream = |entries: &str, bytes: &[u8]| {
        let mut s = format!("<< {entries} /Length {} >>\nstream\n", bytes.len()).into_bytes();
        s.extend_from_slice(bytes);
        s.extend_from_slice(b"\nendstream");
        s
    };
    list.push(stream("", content));
    for o in objects {
        list.push(match o {
            Object::Dict(d) => d.clone().into_bytes(),
            Object::Stream(entries, bytes) => stream(entries, bytes),
        });
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in list.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).into_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", list.len() + 1);
    for at in offsets {
        let _ = writeln!(table, "{at:010} 00000 n ");
    }
    let _ = write!(
        table,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        list.len() + 1
    );
    out.extend(table.into_bytes());
    out
}

/// A TrueType font program of one glyph (mitcad#5319), for the tests of a
/// PDF page's embedded fonts: 1000 units to the em, its glyph 1 a square
/// from (100, 0) to (500, 400) advancing 600, its character code 65 (`A`)
/// mapped to it by a Macintosh `cmap` subtable.
pub fn square_font() -> Vec<u8> {
    let be16 = |v: i32| (v as i16).to_be_bytes();
    let mut head = Vec::new();
    head.extend([0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    head.extend(0x5f0f_3cf5u32.to_be_bytes());
    head.extend(be16(0));
    head.extend(be16(1000));
    head.extend([0u8; 16]);
    for v in [100, 0, 500, 400, 0, 8, 2, 0, 0] {
        head.extend(be16(v));
    }
    let mut hhea = Vec::new();
    hhea.extend([0, 1, 0, 0]);
    for v in [800, -200, 0, 600, 0, 0, 500, 1, 0, 0, 0, 0, 0, 0, 0, 2] {
        hhea.extend(be16(v));
    }
    let mut maxp = Vec::new();
    maxp.extend([0, 1, 0, 0]);
    for v in [2, 4, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0] {
        maxp.extend(be16(v));
    }
    let mut hmtx = Vec::new();
    for v in [600, 0, 600, 100] {
        hmtx.extend(be16(v));
    }
    let mut glyf = Vec::new();
    for v in [1, 100, 0, 500, 400, 3, 0] {
        glyf.extend(be16(v));
    }
    glyf.extend([1u8; 4]);
    for v in [100, 400, 0, -400, 0, 0, 400, 0] {
        glyf.extend(be16(v));
    }
    let mut loca = Vec::new();
    for v in [0, 0, glyf.len() as i32 / 2] {
        loca.extend(be16(v));
    }
    let mut cmap = Vec::new();
    for v in [0, 1, 1, 0] {
        cmap.extend(be16(v));
    }
    cmap.extend(12u32.to_be_bytes());
    for v in [0, 262, 0] {
        cmap.extend(be16(v));
    }
    let mut ids = [0u8; 256];
    ids[65] = 1;
    cmap.extend(ids);
    let tables: [(&[u8; 4], Vec<u8>); 7] = [
        (b"cmap", cmap),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    let mut out = Vec::new();
    out.extend([0, 1, 0, 0]);
    for v in [7, 64, 2, 48] {
        out.extend(be16(v));
    }
    let mut body = Vec::new();
    let start = 12 + 16 * tables.len();
    for (tag, data) in &tables {
        out.extend(*tag);
        out.extend([0u8; 4]);
        out.extend(((start + body.len()) as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        body.extend(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
    }
    out.extend(body);
    out
}
