// SPDX-License-Identifier: MIT
//! Typed input of the command line (mitcad#4735): coordinates, lengths,
//! angles, numbers and options, read for the request they answer in the
//! drawing's units and formats (mitcad#4900) and its user coordinate
//! system.

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::P2;

use super::{Ask, CommandOption, Request, Value};
use crate::units::DrawingUnits;

pub use crate::units::parse_number;

/// Typed coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coord {
    /// `x,y` or `distance<angle` (`#` before them too): a point in the
    /// drawing.
    Absolute(P2),
    /// `@dx,dy`, `@distance<angle` or `@` alone: an offset from the last
    /// point given.
    Relative(P2),
    /// A number alone: a direct distance, a length or an angle, as the
    /// request reads it.
    Bare(f64),
}

/// Typed coordinates with how they are read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypedCoord {
    pub coord: Coord,
    /// Marked `*`: in the world's coordinates, not the user coordinate
    /// system's.
    pub world: bool,
}

/// A user coordinate system: typed coordinates not marked `*` are read in
/// it. The world's only until mitcad#4902 gives others
/// ([`super::CommandLine::set_ucs`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ucs {
    /// Its origin in the world's coordinates.
    pub origin: P2,
    /// Its x axis's angle from the world's, radians counter-clockwise.
    pub angle: f64,
}

impl Ucs {
    /// The world's coordinates.
    pub const WORLD: Ucs = Ucs {
        origin: [0.0, 0.0],
        angle: 0.0,
    };

    /// An offset in it as the world's.
    pub fn offset_to_world(&self, d: P2) -> P2 {
        let (s, c) = self.angle.sin_cos();
        [d[0] * c - d[1] * s, d[0] * s + d[1] * c]
    }

    /// A point in it as the world's.
    pub fn point_to_world(&self, p: P2) -> P2 {
        let d = self.offset_to_world(p);
        [self.origin[0] + d[0], self.origin[1] + d[1]]
    }
}

impl Default for Ucs {
    fn default() -> Self {
        Ucs::WORLD
    }
}

/// `distance<angle` as an offset, in the drawing's units and formats.
fn parse_polar(text: &str, units: &DrawingUnits) -> Option<P2> {
    let (distance, angle) = text.split_once('<')?;
    let distance = units.parse_length(distance)?;
    let angle = units.parse_angle(angle)?;
    let (s, c) = angle.sin_cos();
    Some([distance * c, distance * s])
}

/// `x,y` as a point, in the drawing's units.
fn parse_pair(text: &str, units: &DrawingUnits) -> Option<P2> {
    let (x, y) = text.split_once(',')?;
    Some([units.parse_length(x)?, units.parse_length(y)?])
}

/// Typed coordinates in millimetres and degrees: `x,y`, `@dx,dy`,
/// `@distance<angle`, `distance<angle`, `@` or a number alone; None for
/// anything else. [`parse_coord_in`] reads them in a drawing's units.
pub fn parse_coord(text: &str) -> Option<Coord> {
    parse_coord_in(text, &DrawingUnits::default()).map(|t| t.coord)
}

/// Typed coordinates in a drawing's units and formats (lengths with feet
/// and inches, `12'6"`, angles in its angle format): `x,y`,
/// `distance<angle`, relative `@dx,dy`, `@distance<angle` and `@` alone,
/// `#` before absolute ones and `*` before either for the world's
/// coordinates (`#*x,y`, `@*dx,dy`), or a length alone. None for anything
/// else.
pub fn parse_coord_in(text: &str, units: &DrawingUnits) -> Option<TypedCoord> {
    let mut rest = text.trim();
    let (mut relative, mut absolute, mut world) = (false, false, false);
    loop {
        let (flag, after) = match rest.chars().next() {
            Some('@') => (&mut relative, &rest[1..]),
            Some('#') => (&mut absolute, &rest[1..]),
            Some('*') => (&mut world, &rest[1..]),
            _ => break,
        };
        if *flag {
            return None;
        }
        *flag = true;
        rest = after.trim_start();
    }
    if relative && absolute {
        return None;
    }
    let coord = if rest.is_empty() {
        if !relative {
            return None;
        }
        Coord::Relative([0.0, 0.0])
    } else if rest.contains(',') {
        let p = parse_pair(rest, units)?;
        if relative {
            Coord::Relative(p)
        } else {
            Coord::Absolute(p)
        }
    } else if rest.contains('<') {
        let p = parse_polar(rest, units)?;
        if relative {
            Coord::Relative(p)
        } else {
            Coord::Absolute(p)
        }
    } else if relative || absolute || world {
        return None;
    } else {
        Coord::Bare(units.parse_length(rest)?)
    };
    Some(TypedCoord { coord, world })
}

/// What typed text is read with: the drawing's units, the user
/// coordinate system, the last point given (which relative coordinates
/// start from; the origin before any) and where the pointer is (the
/// direction of a direct distance).
#[derive(Clone, Copy, Debug)]
pub struct Typing<'a> {
    pub units: &'a DrawingUnits,
    pub ucs: Ucs,
    pub last_point: Option<P2>,
    pub cursor: Option<P2>,
}

/// The option typed text names: the one whose id or name it is, or else
/// the only one whose name begins with it (in any case). Ok(None) when it
/// names none; a refusal when it begins several.
pub fn match_option<'a>(
    text: &str,
    options: &'a [CommandOption],
) -> Result<Option<&'a CommandOption>, String> {
    let typed = text.trim().to_lowercase();
    if typed.is_empty() {
        return Ok(None);
    }
    if let Some(exact) = options
        .iter()
        .find(|o| o.id.to_lowercase() == typed || o.name.to_lowercase() == typed)
    {
        return Ok(Some(exact));
    }
    let begun: Vec<&CommandOption> = options
        .iter()
        .filter(|o| o.name.to_lowercase().starts_with(&typed))
        .collect();
    match begun.as_slice() {
        // A name that starts in lowercase and has its key letter in
        // uppercase (`eXit`, mitcad#5221) is typed by that letter.
        [] => Ok(options
            .iter()
            .find(|o| key_letter(&o.name) == Some(typed.as_str()))),
        [one] => Ok(Some(*one)),
        several => {
            let names: Vec<&str> = several.iter().map(|o| o.name.as_str()).collect();
            Err(format!(
                "“{}” begins {}: type more of the option's name.",
                text.trim(),
                names.join(", ")
            ))
        }
    }
}

/// The key letter of an option's name in the classic form `eXit`: its
/// first uppercase letter, lowercased, when the name starts in lowercase;
/// None for another name.
fn key_letter(name: &str) -> Option<&'static str> {
    const LETTERS: [&str; 26] = [
        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r",
        "s", "t", "u", "v", "w", "x", "y", "z",
    ];
    if !name.starts_with(|c: char| c.is_ascii_lowercase()) {
        return None;
    }
    let key = name.chars().find(char::is_ascii_uppercase)?;
    Some(LETTERS[usize::from(key as u8 - b'A')])
}

/// A number as the command line shows it: at most four decimals, without
/// trailing zeros.
pub fn show_number(v: f64) -> String {
    let text = format!("{v:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

fn distance(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The value typed text gives a request, in millimetres and degrees, the
/// world's coordinates ([`read_typed_in`] reads it as a drawing does).
///
/// - `last_point`: the last point given, which relative coordinates start
///   from (the origin before any);
/// - `cursor`: where the pointer is, the direction of a direct distance.
pub fn read_typed(
    text: &str,
    request: &Request,
    last_point: Option<P2>,
    cursor: Option<P2>,
) -> Result<Value, String> {
    let units = DrawingUnits::default();
    let typing = Typing {
        units: &units,
        ucs: Ucs::WORLD,
        last_point,
        cursor,
    };
    read_typed_in(text, request, &typing)
}

/// What to type for a point.
const POINT_FORMS: &str = "type x,y, @dx,dy or @distance<angle";

/// The value typed text gives a request, read in the drawing's units and
/// formats and the user coordinate system of `typing`.
pub fn read_typed_in(text: &str, request: &Request, typing: &Typing<'_>) -> Result<Value, String> {
    let typed = text.trim();
    let from = typing.last_point.unwrap_or([0.0, 0.0]);
    let ucs = typing.ucs;
    let resolve = |typed: TypedCoord| -> Option<P2> {
        match (typed.coord, typed.world) {
            (Coord::Absolute(p), true) => Some(p),
            (Coord::Absolute(p), false) => Some(ucs.point_to_world(p)),
            (Coord::Relative(d), world) => {
                let d = if world { d } else { ucs.offset_to_world(d) };
                Some([from[0] + d[0], from[1] + d[1]])
            }
            (Coord::Bare(_), _) => None,
        }
    };
    let option = || -> Result<Option<Value>, String> {
        Ok(match_option(typed, &request.options)?.map(|o| Value::Option(o.id.clone())))
    };
    let coord = parse_coord_in(typed, typing.units);
    match request.ask {
        Ask::Point => match coord {
            Some(TypedCoord {
                coord: Coord::Bare(d),
                ..
            }) => {
                let Some(base) = request.base else {
                    return Err(format!("“{typed}” is no point: {POINT_FORMS}."));
                };
                let Some(toward) = typing.cursor.filter(|c| distance(base, *c) > 0.0) else {
                    return Err(
                        "Move the pointer the way to go, then type the distance.".to_string()
                    );
                };
                let len = distance(base, toward);
                Ok(Value::Point([
                    base[0] + (toward[0] - base[0]) * d / len,
                    base[1] + (toward[1] - base[1]) * d / len,
                ]))
            }
            Some(coord) => Ok(Value::Point(resolve(coord).unwrap_or(from))),
            None => option()?.ok_or_else(|| format!("“{typed}” is no point: {POINT_FORMS}.")),
        },
        Ask::Distance => match coord {
            Some(TypedCoord {
                coord: Coord::Bare(d),
                ..
            }) => Ok(Value::Distance(d)),
            Some(coord) => {
                let Some(base) = request.base else {
                    return Err(format!("“{typed}” is no distance: type a length."));
                };
                Ok(Value::Distance(distance(
                    base,
                    resolve(coord).unwrap_or(from),
                )))
            }
            None => option()?.ok_or_else(|| format!("“{typed}” is no distance: type a length.")),
        },
        Ask::Angle => {
            if let Some(a) = typing.units.parse_angle(typed) {
                // The user coordinate system's x axis is angle 0.
                return Ok(Value::Angle(a + ucs.angle));
            }
            match (coord, request.base) {
                (Some(coord), Some(base)) if !matches!(coord.coord, Coord::Bare(_)) => {
                    let p = resolve(coord).unwrap_or(from);
                    if distance(base, p) == 0.0 {
                        return Err("The point is the base point: it gives no angle.".to_string());
                    }
                    Ok(Value::Angle((p[1] - base[1]).atan2(p[0] - base[0])))
                }
                _ => option()?.ok_or_else(|| format!("“{typed}” is no angle.")),
            }
        }
        Ask::Number => match parse_number(typed) {
            Some(n) => Ok(Value::Number(n)),
            None => option()?.ok_or_else(|| format!("“{typed}” is no number.")),
        },
        Ask::Text => {
            let exact = request.options.iter().find(|o| {
                o.id.eq_ignore_ascii_case(typed) || o.name.to_lowercase() == typed.to_lowercase()
            });
            Ok(match exact {
                Some(o) => Value::Option(o.id.clone()),
                None => Value::Text(typed.to_string()),
            })
        }
        Ask::Selection => option()?.ok_or_else(|| "Select the entities in the view.".to_string()),
        // Typed coordinates pick the entity nearest to them (mitcad#4742).
        Ask::Entity => match coord {
            Some(coord) if !matches!(coord.coord, Coord::Bare(_)) => {
                Ok(Value::Point(resolve(coord).unwrap_or(from)))
            }
            _ => option()?.ok_or_else(|| {
                format!("“{typed}” is no point: pick the object in the view or {POINT_FORMS}.")
            }),
        },
        Ask::Choice => option()?.ok_or_else(|| {
            let names: Vec<&str> = request.options.iter().map(|o| o.name.as_str()).collect();
            format!("Choose one of {}.", names.join(", "))
        }),
    }
}
