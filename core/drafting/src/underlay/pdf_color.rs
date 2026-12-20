// SPDX-License-Identifier: MIT
//! A PDF page's color spaces (mitcad#5319), for its paths', texts',
//! images' and shadings' colors in red, green and blue: the device spaces
//! (gray, RGB, CMYK), the calibrated and ICC-based ones by their device
//! space of as many components, L*a*b*, indexed colors, separations and
//! DeviceN colors through their tint functions, and patterns (whose
//! colors are their shadings').

use super::pdf_file::{Dict, Obj, PdfFile};
use super::pdf_function::Function;

/// How deep color spaces within color spaces are followed.
const MAX_DEPTH: usize = 6;

#[derive(Clone, Debug)]
pub(crate) enum ColorSpace {
    Gray,
    Rgb,
    Cmyk,
    /// L*a*b*, shown relative to its white point.
    Lab {
        range: [f64; 4],
    },
    Indexed {
        base: Box<ColorSpace>,
        high: usize,
        table: Vec<u8>,
    },
    /// A separation (one colorant) or DeviceN (`count` colorants): its
    /// tints through `tint` into `alternate`; `none` paints nothing.
    Tinted {
        count: usize,
        alternate: Box<ColorSpace>,
        tint: Option<Function>,
        none: bool,
        all: bool,
    },
    /// A pattern, colored by itself, or by `under`'s color when it is an
    /// uncolored one.
    Pattern(Option<Box<ColorSpace>>),
}

fn byte(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl ColorSpace {
    /// A color space by its name or array, a name looked up among the
    /// resources' `/ColorSpace` when it is not a device space's.
    pub(crate) fn parse(file: &PdfFile, o: &Obj, resources: &Dict) -> Option<ColorSpace> {
        ColorSpace::parse_at(file, o, resources, 0)
    }

    fn parse_at(file: &PdfFile, o: &Obj, resources: &Dict, depth: usize) -> Option<ColorSpace> {
        if depth > MAX_DEPTH {
            return None;
        }
        let o = file.resolve(o);
        match &o {
            Obj::Name(n) => match n.as_str() {
                "DeviceGray" | "G" | "CalGray" => Some(ColorSpace::Gray),
                "DeviceRGB" | "RGB" | "CalRGB" => Some(ColorSpace::Rgb),
                "DeviceCMYK" | "CMYK" => Some(ColorSpace::Cmyk),
                "Pattern" => Some(ColorSpace::Pattern(None)),
                other => {
                    let named = file.entry(resources, "ColorSpace");
                    let found = named.dict()?.get(other)?.clone();
                    ColorSpace::parse_at(file, &found, resources, depth + 1)
                }
            },
            Obj::Array(items) => {
                let family = file.resolve(items.first()?);
                let family = family.name()?;
                let arg = |i: usize| items.get(i).map(|o| file.resolve(o)).unwrap_or(Obj::Null);
                match family {
                    "DeviceGray" | "G" | "CalGray" => Some(ColorSpace::Gray),
                    "DeviceRGB" | "RGB" | "CalRGB" => Some(ColorSpace::Rgb),
                    "DeviceCMYK" | "CMYK" => Some(ColorSpace::Cmyk),
                    "ICCBased" => {
                        let stream = arg(1);
                        let dict = stream.dict()?;
                        if let Some(alt) = dict.get("Alternate")
                            && let Some(cs) = ColorSpace::parse_at(file, alt, resources, depth + 1)
                        {
                            return Some(cs);
                        }
                        match file.entry(dict, "N").num().unwrap_or(3.0) as i64 {
                            1 => Some(ColorSpace::Gray),
                            4 => Some(ColorSpace::Cmyk),
                            _ => Some(ColorSpace::Rgb),
                        }
                    }
                    "Lab" => {
                        let d = arg(1);
                        let nums = |key: &str| -> Vec<f64> {
                            match d.dict().map(|d| file.entry(d, key)) {
                                Some(Obj::Array(a)) => {
                                    a.iter().filter_map(|i| file.resolve(i).num()).collect()
                                }
                                _ => Vec::new(),
                            }
                        };
                        let r = nums("Range");
                        let range = if r.len() == 4 {
                            [r[0], r[1], r[2], r[3]]
                        } else {
                            [-100.0, 100.0, -100.0, 100.0]
                        };
                        Some(ColorSpace::Lab { range })
                    }
                    "Indexed" | "I" => {
                        let base = ColorSpace::parse_at(file, items.get(1)?, resources, depth + 1)?;
                        let high = arg(2).num().unwrap_or(0.0).clamp(0.0, 255.0) as usize;
                        let table = match file.resolve(items.get(3)?) {
                            Obj::Str(s) => s,
                            Obj::Stream(d, raw) => file.decode(&d, &raw).ok()?,
                            _ => return None,
                        };
                        Some(ColorSpace::Indexed {
                            base: Box::new(base),
                            high,
                            table,
                        })
                    }
                    "Separation" | "DeviceN" => {
                        let (count, none, all) = if family == "Separation" {
                            let name = arg(1);
                            let n = name.name().unwrap_or("");
                            (1, n == "None", n == "All")
                        } else {
                            let names = arg(1);
                            let list = names.array().map(<[Obj]>::to_vec).unwrap_or_default();
                            let none =
                                !list.is_empty() && list.iter().all(|o| o.name() == Some("None"));
                            (list.len().max(1), none, false)
                        };
                        let alternate =
                            ColorSpace::parse_at(file, items.get(2)?, resources, depth + 1)
                                .unwrap_or(ColorSpace::Gray);
                        let tint = items.get(3).and_then(|f| Function::parse(file, f));
                        Some(ColorSpace::Tinted {
                            count,
                            alternate: Box::new(alternate),
                            tint,
                            none,
                            all,
                        })
                    }
                    "Pattern" => {
                        let under = items
                            .get(1)
                            .and_then(|u| ColorSpace::parse_at(file, u, resources, depth + 1));
                        Some(ColorSpace::Pattern(under.map(Box::new)))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// How many components a color of it has.
    pub(crate) fn components(&self) -> usize {
        match self {
            ColorSpace::Gray | ColorSpace::Indexed { .. } => 1,
            ColorSpace::Rgb | ColorSpace::Lab { .. } => 3,
            ColorSpace::Cmyk => 4,
            ColorSpace::Tinted { count, .. } => *count,
            ColorSpace::Pattern(under) => under.as_ref().map_or(0, |u| u.components()),
        }
    }

    /// The color a space starts with when it is set.
    pub(crate) fn initial(&self) -> Vec<f64> {
        match self {
            ColorSpace::Cmyk => vec![0.0, 0.0, 0.0, 1.0],
            ColorSpace::Tinted { count, .. } => vec![1.0; *count],
            ColorSpace::Lab { range, .. } => {
                vec![
                    0.0,
                    0.0f64.clamp(range[0], range[1]),
                    0.0f64.clamp(range[2], range[3]),
                ]
            }
            other => vec![0.0; other.components()],
        }
    }

    /// An image's default decode ranges for `bits` per component.
    pub(crate) fn default_decode(&self, bits: u32) -> Vec<f64> {
        match self {
            ColorSpace::Indexed { .. } => vec![0.0, ((1u64 << bits) - 1) as f64],
            ColorSpace::Lab { range, .. } => {
                vec![0.0, 100.0, range[0], range[1], range[2], range[3]]
            }
            other => (0..other.components()).flat_map(|_| [0.0, 1.0]).collect(),
        }
    }

    /// A color of it in red, green and blue; None when it paints nothing
    /// (a separation of no colorant) or is a pattern.
    pub(crate) fn rgb(&self, c: &[f64]) -> Option<[u8; 3]> {
        let at = |i: usize| c.get(i).copied().unwrap_or(0.0);
        match self {
            ColorSpace::Gray => {
                let g = byte(at(0));
                Some([g, g, g])
            }
            ColorSpace::Rgb => Some([byte(at(0)), byte(at(1)), byte(at(2))]),
            ColorSpace::Cmyk => {
                let k = at(3).clamp(0.0, 1.0);
                Some([
                    byte((1.0 - at(0).clamp(0.0, 1.0)) * (1.0 - k)),
                    byte((1.0 - at(1).clamp(0.0, 1.0)) * (1.0 - k)),
                    byte((1.0 - at(2).clamp(0.0, 1.0)) * (1.0 - k)),
                ])
            }
            ColorSpace::Lab { .. } => Some(lab(at(0), at(1), at(2))),
            ColorSpace::Indexed { base, high, table } => {
                let i = (at(0).round().max(0.0) as usize).min(*high);
                let n = base.components();
                let comps: Vec<f64> = (0..n)
                    .map(|k| f64::from(table.get(i * n + k).copied().unwrap_or(0)) / 255.0)
                    .collect();
                // An indexed Lab table's bytes span its ranges.
                let comps = match base.as_ref() {
                    ColorSpace::Lab { range, .. } => vec![
                        comps[0] * 100.0,
                        range[0] + comps[1] * (range[1] - range[0]),
                        range[2] + comps[2] * (range[3] - range[2]),
                    ],
                    _ => comps,
                };
                base.rgb(&comps)
            }
            ColorSpace::Tinted {
                alternate,
                tint,
                none,
                all,
                count,
            } => {
                if *none {
                    return None;
                }
                if *all {
                    let g = byte(1.0 - at(0));
                    return Some([g, g, g]);
                }
                match tint {
                    Some(f) => {
                        let input: Vec<f64> = (0..*count).map(at).collect();
                        alternate.rgb(&f.eval(&input))
                    }
                    None => {
                        let g = byte(1.0 - at(0));
                        Some([g, g, g])
                    }
                }
            }
            ColorSpace::Pattern(_) => None,
        }
    }
}

/// An L*a*b* color in red, green and blue (sRGB), its white point taken
/// to sRGB's.
fn lab(l: f64, a: f64, b: f64) -> [u8; 3] {
    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;
    let g = |t: f64| {
        if t > 6.0 / 29.0 {
            t * t * t
        } else {
            3.0 * (6.0f64 / 29.0).powi(2) * (t - 4.0 / 29.0)
        }
    };
    // Relative to the white point, then on sRGB's (D65) white.
    let (x, y, z) = (g(fx) * 0.9505, g(fy), g(fz) * 1.089);
    let r = 3.2406 * x - 1.5372 * y - 0.4986 * z;
    let gr = -0.9689 * x + 1.8758 * y + 0.0415 * z;
    let bl = 0.0557 * x - 0.2040 * y + 1.0570 * z;
    let gamma = |v: f64| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    [byte(gamma(r)), byte(gamma(gr)), byte(gamma(bl))]
}
