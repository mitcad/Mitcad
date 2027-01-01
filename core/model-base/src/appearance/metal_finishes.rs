// SPDX-License-Identifier: MIT
//! The finishes of the library's metals (mitcad#8222): steel, aluminum,
//! brass and copper, each polished, bead blasted, milled, turned and engine
//! turned.
//!
//! The polished ones are plain values. The others have images of MitCad's
//! own, made here from noise with fixed seeds when the library is first
//! used: small, so that this takes no time to speak of and no file has to
//! be shipped with the programs, as the woods' are
//! ([`wood_textures`](super::wood_textures)). Each finish has a normal map
//! (OpenGL convention, green up) and a roughness map, which its four metals
//! share, and those with marks a base colour image per metal, whose mean in
//! linear light is the look's colour, so that a body keeps its colour where
//! textures are not drawn. The images repeat at their edges.
//!
//! The image's width runs along the marks: the `grain` projection lays the
//! milled ones along the grain, the `rings` projection the turned ones
//! around the axis.

use std::f64::consts::PI;
use std::sync::LazyLock;

use super::wood_textures::SOURCE;
use super::{
    Color, ImageData, Projection, Texture, TextureMap, TextureSource, linear_to_srgb,
    srgb_to_linear,
};

/// The library's looks of one metal, the order a material lists them in.
const METALS: [&[&str]; 4] = [
    &[
        "steel_satin",
        "steel_polished",
        "steel_bead_blasted",
        "steel_milled",
        "steel_turned",
        "steel_engine_turned",
    ],
    &[
        "aluminum_anodized",
        "aluminum_polished",
        "aluminum_bead_blasted",
        "aluminum_milled",
        "aluminum_turned",
        "aluminum_engine_turned",
    ],
    &[
        "brass_polished",
        "brass_bead_blasted",
        "brass_milled",
        "brass_turned",
        "brass_engine_turned",
    ],
    &[
        "copper",
        "copper_polished",
        "copper_bead_blasted",
        "copper_milled",
        "copper_turned",
        "copper_engine_turned",
    ],
];

/// The looks of [`METALS`] the library had before the finishes.
const EARLIER: [&str; 5] = [
    "steel_satin",
    "steel_polished",
    "aluminum_anodized",
    "brass_polished",
    "copper",
];

/// The other looks of the metal that `look` is one of, which a material
/// that shows it offers beside it; none for the look of anything else.
pub fn other_finishes(look: &str) -> Vec<String> {
    METALS
        .iter()
        .filter(|looks| looks.contains(&look))
        .flat_map(|looks| looks.iter())
        .filter(|id| **id != look)
        .map(|id| (*id).to_owned())
        .collect()
}

/// Whether `id` is a look the library took with the finishes.
pub(super) fn is_finish(id: &str) -> bool {
    METALS.iter().any(|looks| looks.contains(&id)) && !EARLIER.contains(&id)
}

/// How a finish's images are made and laid.
struct Finish {
    /// What a look's id has after its metal.
    id: &'static str,
    /// The images' width and height in pixels.
    pixels: [usize; 2],
    /// One repeat on the body, mm.
    size: [f64; 2],
    projection: Projection,
    /// The roughness map's mean, its looks' roughness.
    roughness: f64,
    /// The mean slope of the normal map's relief.
    slope: f64,
    make: fn([usize; 2]) -> Fields,
}

/// A finish's images as numbers, row by row from the top.
struct Fields {
    /// How much lighter each point is, as a logarithm; none for a finish
    /// without a colour image.
    tone: Option<Vec<f64>>,
    /// Any unit: the normal map takes its slopes ([`Finish::slope`]).
    height: Vec<f64>,
    /// Added to the roughness.
    rough: Vec<f64>,
}

static FINISHES: [Finish; 4] = [
    Finish {
        id: "bead_blasted",
        pixels: [256, 256],
        size: [20.0, 20.0],
        projection: Projection::Box,
        roughness: 0.6,
        slope: 0.16,
        make: bead_blasted,
    },
    Finish {
        id: "milled",
        pixels: [128, 512],
        size: [60.0, 60.0],
        projection: Projection::Grain,
        roughness: 0.32,
        slope: 0.16,
        make: milled,
    },
    Finish {
        id: "turned",
        pixels: [64, 512],
        size: [40.0, 12.0],
        projection: Projection::Rings,
        roughness: 0.26,
        slope: 0.17,
        make: turned,
    },
    Finish {
        id: "engine_turned",
        pixels: [256, 256],
        size: [16.0, 16.0],
        projection: Projection::Rings,
        roughness: 0.24,
        slope: 0.17,
        make: engine_turned,
    },
];

/// A finish with the images its metals share.
struct Made {
    finish: &'static Finish,
    tone: Option<Vec<f64>>,
    normal: ImageData,
    roughness: ImageData,
}

/// The texture of a library look of a metal, `rgb` its colour; none when
/// it is not one of the finishes with images.
pub(super) fn texture(id: &str, rgb: Color) -> Option<Texture> {
    static MADE: LazyLock<Vec<Made>> = LazyLock::new(|| FINISHES.iter().map(made).collect());
    if !is_finish(id) {
        return None;
    }
    let (_, finish) = id.split_once('_')?;
    let made = MADE.iter().find(|m| m.finish.id == finish)?;
    let map = |kind: &str, image: &ImageData| TextureMap {
        path: format!("{finish}-{kind}.png"),
        data: Some(image.clone()),
        ..TextureMap::default()
    };
    let color = made
        .tone
        .as_ref()
        .map(|tone| ImageData::from_bytes(&color_image(tone, made.finish.pixels, rgb)));
    Some(Texture {
        path: color
            .as_ref()
            .map(|_| format!("{id}-color.png"))
            .unwrap_or_default(),
        data: color,
        size: made.finish.size,
        projection: made.finish.projection,
        normal: Some(map("normal", &made.normal)),
        roughness: Some(map("roughness", &made.roughness)),
        source: Some(TextureSource {
            id: SOURCE.to_owned(),
            asset: id.to_owned(),
            license: Some("MIT".to_owned()),
            ..TextureSource::default()
        }),
        ..Texture::default()
    })
}

fn made(finish: &'static Finish) -> Made {
    let fields = (finish.make)(finish.pixels);
    let mean = fields.rough.iter().sum::<f64>() / fields.rough.len() as f64;
    let rough: Vec<u8> = fields
        .rough
        .iter()
        .map(|r| byte(finish.roughness + r - mean))
        .collect();
    Made {
        finish,
        tone: fields.tone,
        normal: ImageData::from_bytes(&png(
            finish.pixels,
            &Pixels::Rgb(&normals(finish, &fields.height)),
        )),
        roughness: ImageData::from_bytes(&png(finish.pixels, &Pixels::Grey(&rough))),
    }
}

fn byte(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The normal map of a relief, its slopes scaled to the finish's.
fn normals(finish: &Finish, height: &[f64]) -> Vec<u8> {
    let [w, h] = finish.pixels;
    // The pixels are not square on the body: u's slopes in v's unit.
    let narrow = (w as f64 / finish.size[0]) / (h as f64 / finish.size[1]);
    let at = |x: usize, y: usize| height[(y % h) * w + x % w];
    let slopes: Vec<[f64; 2]> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            [
                0.5 * narrow * (at(x + 1, y) - at(x + w - 1, y)),
                // v grows up the image, the rows go down it.
                0.5 * (at(x, y + h - 1) - at(x, y + 1)),
            ]
        })
        .collect();
    let mean = slopes.iter().map(|[a, b]| a * a + b * b).sum::<f64>() / slopes.len() as f64;
    let scale = finish.slope / mean.sqrt().max(1e-12);
    slopes
        .iter()
        .flat_map(|[a, b]| {
            let (a, b) = (a * scale, b * scale);
            let length = (a * a + b * b + 1.0).sqrt();
            [-a / length, -b / length, 1.0 / length].map(|c| byte(0.5 * c + 0.5))
        })
        .collect()
}

/// The base colour image: `rgb` lighter and darker by the tone, its mean in
/// linear light kept. One byte a point, with its 256 colours.
fn color_image(tone: &[f64], pixels: [usize; 2], rgb: Color) -> Vec<u8> {
    let low = tone.iter().copied().fold(f64::INFINITY, f64::min);
    let high = tone.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let step = (high - low).max(1e-12) / 255.0;
    let points: Vec<u8> = tone
        .iter()
        .map(|t| ((t - low) / step).round() as u8)
        .collect();
    let light: Vec<f64> = (0..256)
        .map(|i| (low + step * f64::from(i)).exp())
        .collect();
    let mean = points.iter().map(|p| light[usize::from(*p)]).sum::<f64>() / points.len() as f64;
    let base = rgb.map(srgb_to_linear);
    let palette: Vec<u8> = light
        .iter()
        .flat_map(|l| base.map(|c| byte(linear_to_srgb(c * l / mean))))
        .collect();
    png(pixels, &Pixels::Palette(&points, &palette))
}

// ------------------------------------------------------------- the marks

/// Well-mixed bits of a number and a seed, as a share of one.
fn random(n: usize, seed: u64) -> f64 {
    let mut h = (n as u64)
        .wrapping_add(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15))
        .wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Repeating noise of mean 0 and deviation 1, smooth over `along` pixels in
/// the width and `across` in the height.
fn noise([w, h]: [usize; 2], along: f64, across: f64, seed: u64) -> Vec<f64> {
    let mut field: Vec<f64> = (0..w * h).map(|i| random(i, seed) - 0.5).collect();
    let mut line = Vec::new();
    for y in 0..h {
        line.clear();
        line.extend_from_slice(&field[y * w..(y + 1) * w]);
        smooth(&mut line, along);
        field[y * w..(y + 1) * w].copy_from_slice(&line);
    }
    for x in 0..w {
        line.clear();
        line.extend((0..h).map(|y| field[y * w + x]));
        smooth(&mut line, across);
        for (y, value) in line.iter().enumerate() {
            field[y * w + x] = *value;
        }
    }
    let n = field.len() as f64;
    let mean = field.iter().sum::<f64>() / n;
    let deviation = (field.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n).sqrt();
    field
        .iter()
        .map(|v| (v - mean) / deviation.max(1e-12))
        .collect()
}

/// A repeating line smoothed three times by a moving mean, near enough a
/// Gaussian of this deviation (pixels).
fn smooth(line: &mut [f64], deviation: f64) {
    let n = line.len();
    let reach = (((4.0 * deviation * deviation + 1.0).sqrt() - 1.0) / 2.0).round() as usize;
    let reach = reach.min((n - 1) / 2);
    if reach == 0 {
        return;
    }
    let mut from = vec![0.0; n];
    for _ in 0..3 {
        from.copy_from_slice(line);
        let mut sum: f64 = (0..=2 * reach).map(|k| from[(n + k - reach) % n]).sum();
        for (i, value) in line.iter_mut().enumerate() {
            *value = sum / (2 * reach + 1) as f64;
            sum += from[(i + reach + 1) % n] - from[(n + i - reach) % n];
        }
    }
}

/// Small overlapping dents, the same every way.
fn bead_blasted(pixels: [usize; 2]) -> Fields {
    let fine = noise(pixels, 1.6, 1.6, 1);
    let wide = noise(pixels, 4.0, 4.0, 2);
    let rough = noise(pixels, 2.5, 2.5, 3);
    Fields {
        tone: None,
        height: fine.iter().zip(&wide).map(|(f, w)| f + 0.5 * w).collect(),
        rough: rough.iter().map(|r| 0.04 * r).collect(),
    }
}

/// Straight cutter marks: fine lines, and the broader bands of the cutter's
/// passes.
fn milled(pixels: [usize; 2]) -> Fields {
    let [w, h] = pixels;
    let fine = noise(pixels, 10.0, 0.8, 4);
    let lines = noise(pixels, 24.0, 1.4, 5);
    let pass = |i: usize| (12.0 * PI * (i / w) as f64 / h as f64).cos();
    Fields {
        tone: Some(
            (0..w * h)
                .map(|i| 0.055 * fine[i] + 0.06 * lines[i] + 0.035 * pass(i))
                .collect(),
        ),
        height: (0..w * h).map(|i| 0.6 * fine[i] + lines[i]).collect(),
        rough: lines.iter().map(|l| 0.03 * l).collect(),
    }
}

/// A tool's feed marks: even grooves, each a little different, with slow
/// changes from cut to cut.
fn turned(pixels: [usize; 2]) -> Fields {
    const GROOVES: usize = 24;
    let [w, h] = pixels;
    let scratches = noise(pixels, 14.0, 0.8, 6);
    let slow = noise([1, h], 0.0, 26.0, 7);
    let mut tone = Vec::with_capacity(w * h);
    let mut height = Vec::with_capacity(w * h);
    let mut rough = Vec::with_capacity(w * h);
    for (i, scratch) in scratches.iter().enumerate() {
        let y = i / w;
        let place = (y * GROOVES) as f64 / h as f64;
        let groove = place.floor() as usize;
        let shine = 3.4 * (random(groove, 8) - 0.5);
        let depth = 0.55 + 0.45 * random(groove, 9);
        let profile = depth * (PI * place.fract()).sin();
        tone.push(0.12 * profile + 0.045 * shine + 0.05 * slow[y] + 0.03 * scratch);
        height.push(4.0 * profile + 0.25 * scratch);
        rough.push(0.03 * shine + 0.01 * scratch);
    }
    Fields {
        tone: Some(tone),
        height,
        rough,
    }
}

/// Overlapping round spots in rows, every other row half a spot on, each
/// polished round its own middle, so that it shines in two fans.
fn engine_turned([w, h]: [usize; 2]) -> Fields {
    const STEPS: usize = 256;
    let pitch = w as f64 / 2.0;
    let radius = 0.66 * pitch;
    let marks = noise([STEPS, 1], 1.4, 0.0, 10);
    let mut tone = Vec::with_capacity(w * h);
    let mut height = Vec::with_capacity(w * h);
    let mut rough = Vec::with_capacity(w * h);
    for i in 0..w * h {
        let (x, y) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
        let (dx, dy) = top_spot(x / pitch, y / pitch, radius / pitch);
        let r = dx.hypot(dy) * pitch / radius;
        // The rows go down the image, the angle turns up it.
        let fans = (2.0 * ((-dy).atan2(dx) - 0.6)).cos();
        let ring = marks[((r * (STEPS - 1) as f64) as usize).min(STEPS - 1)];
        let edge = ((r - 0.93) / 0.07).clamp(0.0, 1.0);
        tone.push(0.2 * fans * (r / 0.2).min(1.0) + 0.05 * ring - 0.22 * edge);
        height.push(1.3 * ring - 2.0 * edge);
        rough.push(0.03 * ring + 0.05 * edge);
    }
    Fields {
        tone: Some(tone),
        height,
        rough,
    }
}

/// The way from the middle of the last spot made over a point to it, in
/// spots: the later row over the earlier, in a row the later spot.
fn top_spot(x: f64, y: f64, radius: f64) -> (f64, f64) {
    let last = (y + radius - 0.5).floor();
    for row in [last, last - 1.0] {
        let on = 0.25 + 0.5 * row.rem_euclid(2.0);
        let dy = y - row - 0.5;
        let last = (x + radius - on).floor();
        for column in [last, last - 1.0] {
            let dx = x - column - on;
            if dx.hypot(dy) <= radius {
                return (dx, dy);
            }
        }
    }
    (0.0, 0.0)
}

// -------------------------------------------------------------- the files

/// An image's points, 8 bits a value.
enum Pixels<'a> {
    Grey(&'a [u8]),
    Rgb(&'a [u8]),
    /// Each point the number of one of 256 colours (RGB).
    Palette(&'a [u8], &'a [u8]),
}

/// A PNG file, its rows stored as they are: the images are small, and
/// packing them would take longer than everything else here.
fn png([w, h]: [usize; 2], pixels: &Pixels) -> Vec<u8> {
    let (kind, values, bytes) = match pixels {
        Pixels::Grey(values) => (0, *values, 1),
        Pixels::Rgb(values) => (2, *values, 3),
        Pixels::Palette(values, _) => (3, *values, 1),
    };
    let mut rows = Vec::with_capacity((w * bytes + 1) * h);
    for row in values.chunks(w * bytes) {
        rows.push(0);
        rows.extend_from_slice(row);
    }
    // A zlib stream of stored blocks.
    let mut data = vec![0x78, 0x01];
    let blocks = rows.chunks(0xffff);
    let last = blocks.len() - 1;
    for (i, block) in blocks.enumerate() {
        let length = block.len() as u16;
        data.push(u8::from(i == last));
        data.extend_from_slice(&length.to_le_bytes());
        data.extend_from_slice(&(!length).to_le_bytes());
        data.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for byte in &rows {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    data.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut head = Vec::with_capacity(13);
    head.extend_from_slice(&(w as u32).to_be_bytes());
    head.extend_from_slice(&(h as u32).to_be_bytes());
    head.extend_from_slice(&[8, kind, 0, 0, 0]);
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut file, b"IHDR", &head);
    if let Pixels::Palette(_, palette) = pixels {
        chunk(&mut file, b"PLTE", palette);
    }
    chunk(&mut file, b"IDAT", &data);
    chunk(&mut file, b"IEND", &[]);
    file
}

fn chunk(file: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    static CRC: LazyLock<[u32; 256]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            (0..8).fold(i as u32, |c, _| {
                if c & 1 == 1 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                }
            })
        })
    });
    file.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let from = file.len();
    file.extend_from_slice(name);
    file.extend_from_slice(data);
    let crc = file[from..].iter().fold(u32::MAX, |c, byte| {
        CRC[((c ^ u32::from(*byte)) & 0xff) as usize] ^ (c >> 8)
    });
    file.extend_from_slice(&(!crc).to_be_bytes());
}
