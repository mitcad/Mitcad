// SPDX-License-Identifier: MIT
//! The codes printed on grooving, parting and threading tools, for filling
//! a tool's values in: `MGEHR 2020-3` is a 3 mm outside groover on a 20 mm
//! holder, `16ER AG60` an outside 60° insert for many pitches. No standard
//! has these codes as ISO 1832 and 5608 have turning tools' ([`super::insert`]),
//! but many makers write them the same way. Only what a code says is
//! given; the rest is left to the user.
//!
//! Read are:
//!
//! - holders `MGEHR 2020-3` (outside grooving: shank, width), `MGIVR
//!   2520-3` (inside: smallest bore, bar, width), `SER 2020K16` (outside
//!   threading), `SNR0016Q16` and `SIR0016Q16` (inside threading), all
//!   with R or L for the hand, the parting blade `SPB26-3` and its block
//!   `SMBB2026`;
//! - inserts `MGMN300`, `MGGN300` (width), `MRMN300` (a full radius),
//!   `SP300` (parting, 3.1 mm wide: the number is a size), and `16ER AG60`,
//!   `11IR A60`, `16ER 1.5 ISO`, `16IR 14 W`: outside or inside, hand, then
//!   the angle of a partial profile or the pitch and thread of a full one.

use serde::Serialize;

use super::Hand;

/// What a tool is by its code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeKind {
    Grooving,
    Parting,
    Threading,
}

/// What the codes of a grooving, parting or threading tool say (mm,
/// degrees); a value they do not say is none.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LatheCode {
    pub kind: CodeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand: Option<Hand>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside: Option<bool>,
    /// The holder's shank or the bar's diameter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// The corner radius of a full-radius insert.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nose_radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_bore: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    /// Whether a threading insert cuts the thread's full profile, for its
    /// pitch only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_profile: Option<bool>,
    /// The pitch of a full-profile insert.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f64>,
}

impl LatheCode {
    fn new(kind: CodeKind) -> Self {
        LatheCode {
            kind,
            hand: None,
            inside: None,
            size: None,
            width: None,
            nose_radius: None,
            min_bore: None,
            angle: None,
            full_profile: None,
            pitch: None,
        }
    }

    /// Both codes' values, `self`'s where both have one; none when they
    /// are of tools that do not go together.
    fn with(self, other: LatheCode) -> Option<LatheCode> {
        fn agree<T: PartialEq>(a: Option<T>, b: Option<T>) -> bool {
            a.is_none() || b.is_none() || a == b
        }
        // A groover's insert parts off and the other way round: the
        // holder, given first, says which.
        let cuts_off = |k: CodeKind| k != CodeKind::Threading;
        if cuts_off(self.kind) != cuts_off(other.kind)
            || !agree(self.hand, other.hand)
            || !agree(self.inside, other.inside)
        {
            return None;
        }
        Some(LatheCode {
            kind: self.kind,
            hand: self.hand.or(other.hand),
            inside: self.inside.or(other.inside),
            size: self.size.or(other.size),
            width: self.width.or(other.width),
            nose_radius: self.nose_radius.or(other.nose_radius),
            min_bore: self.min_bore.or(other.min_bore),
            angle: self.angle.or(other.angle),
            full_profile: self.full_profile.or(other.full_profile),
            pitch: self.pitch.or(other.pitch),
        })
    }
}

/// Reads the codes of a grooving, parting or threading tool: a holder's, an
/// insert's or both with a semicolon, comma or plus between them. None when
/// no part of the text is such a code, or two do not go together; words a
/// maker adds are passed over.
pub fn parse_lathe_code(text: &str) -> Option<LatheCode> {
    text.split([';', ',', '+'])
        .filter_map(one)
        .map(Some)
        .reduce(|a, b| a?.with(b?))?
}

/// A number at the start of `text`, and the rest.
fn number(text: &str) -> Option<(f64, &str)> {
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    Some((text[..end].parse().ok()?, &text[end..]))
}

/// Two digits as millimetres, and the rest.
fn two(text: &str) -> Option<(f64, &str)> {
    let digits = text.get(..2)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok()?, &text[2..]))
}

fn hand(letter: char) -> Option<Hand> {
    match letter {
        'R' => Some(Hand::Right),
        'L' => Some(Hand::Left),
        _ => None,
    }
}

/// How wide parting inserts are by the number of their code, which names a
/// size and not hundredths of a millimetre: 0.087, 0.122 and 0.161 in, as
/// catalogs of several makes agree. Other sizes are read as parting inserts
/// whose width has to be measured: the part would come out short by what is
/// guessed wrong.
const PARTING_WIDTHS: [(f64, f64); 3] = [(200.0, 2.2), (300.0, 3.1), (400.0, 4.1)];

/// A width a grooving or parting insert may have.
fn width(value: f64) -> Option<f64> {
    (0.3..=20.0).contains(&value).then_some(value)
}

fn one(text: &str) -> Option<LatheCode> {
    let upper: String = text
        .to_uppercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if !upper.is_ascii() {
        return None;
    }
    threading_insert(&upper)
        .or_else(|| holder(&upper))
        .or_else(|| cutting_insert(&upper))
}

/// `16ERAG60`, `11IRA60`, `16ER1.5ISO`, `16IR14W`.
fn threading_insert(code: &str) -> Option<LatheCode> {
    let (size, rest) = two(code)?;
    if ![6.0, 8.0, 11.0, 16.0, 22.0, 27.0].contains(&size) {
        return None;
    }
    let mut letters = rest.chars();
    let inside = match letters.next()? {
        'E' => false,
        'I' => true,
        _ => return None,
    };
    let hand = hand(letters.next()?)?;
    let mut out = LatheCode {
        hand: Some(hand),
        inside: Some(inside),
        ..LatheCode::new(CodeKind::Threading)
    };
    let profile = letters.as_str();
    // A partial profile: a letter or two for its pitches, then its angle.
    let partial = ["AG", "A", "G", "N"]
        .iter()
        .find_map(|p| profile.strip_prefix(p));
    if let Some((angle, _)) = partial.and_then(two)
        && (angle == 60.0 || angle == 55.0)
    {
        out.angle = Some(angle);
        out.full_profile = Some(false);
        return Some(out);
    }
    // A full profile: its pitch (mm, or threads per inch) and its thread.
    if let Some((value, thread)) = number(profile)
        && value > 0.0
    {
        // The longest name first: `UNJ` and `UN`, `BSPT` and `W`.
        let threads = [
            ("ISO", 60.0, true),
            ("BSPT", 55.0, false),
            ("NPT", 60.0, false),
            ("ACME", 29.0, false),
            ("UN", 60.0, false),
            ("TR", 30.0, true),
            ("W", 55.0, false),
        ];
        if let Some((_, angle, metric)) = threads.iter().find(|t| thread.starts_with(t.0)) {
            out.angle = Some(*angle);
            out.full_profile = Some(true);
            out.pitch = Some(if *metric { value } else { 25.4 / value });
        }
    }
    Some(out)
}

fn holder(code: &str) -> Option<LatheCode> {
    let sided = |prefix: &str| {
        let rest = code.strip_prefix(prefix)?;
        Some((hand(rest.chars().next()?)?, &rest[1..]))
    };
    if let Some((hand, rest)) = sided("MGEH") {
        // Height, width, insert width.
        let (_, rest) = two(rest)?;
        let (size, rest) = two(rest)?;
        return Some(LatheCode {
            hand: Some(hand),
            inside: Some(false),
            size: Some(size),
            width: rest
                .strip_prefix('-')
                .and_then(number)
                .and_then(|n| width(n.0)),
            ..LatheCode::new(CodeKind::Grooving)
        });
    }
    if let Some((hand, rest)) = sided("MGIV") {
        // Smallest bore, bar, insert width.
        let (min_bore, rest) = two(rest)?;
        let (size, rest) = two(rest)?;
        return Some(LatheCode {
            hand: Some(hand),
            inside: Some(true),
            size: Some(size),
            min_bore: Some(min_bore),
            width: rest
                .strip_prefix('-')
                .and_then(number)
                .and_then(|n| width(n.0)),
            ..LatheCode::new(CodeKind::Grooving)
        });
    }
    for (prefix, inside) in [("SE", false), ("SN", true), ("SI", true)] {
        if let Some((hand, rest)) = sided(prefix) {
            // Height and width; a round bar has 00 for its height.
            let (_, rest) = two(rest)?;
            let (size, _) = two(rest)?;
            return Some(LatheCode {
                hand: Some(hand),
                inside: Some(inside),
                size: Some(size),
                ..LatheCode::new(CodeKind::Threading)
            });
        }
    }
    if let Some(rest) = code.strip_prefix("SMBB") {
        return Some(LatheCode {
            size: Some(two(rest)?.0),
            ..LatheCode::new(CodeKind::Parting)
        });
    }
    if let Some(rest) = code.strip_prefix("SPB") {
        let (_, rest) = two(rest.trim_start_matches('-'))?;
        let (value, rest) = number(rest.trim_start_matches('-'))?;
        // `SPB26-3 in SMBB2026 block`.
        let block = rest
            .find("SMBB")
            .and_then(|at| two(&rest[at + 4..]))
            .map(|b| b.0);
        // (The 3 is the size of insert it holds, not that insert's width.)
        width(value)?;
        return Some(LatheCode {
            size: block,
            ..LatheCode::new(CodeKind::Parting)
        });
    }
    None
}

/// `MGMN300`, `MGGN300`, `MRMN300`: the width in hundredths; `SP300`: a size
/// ([`PARTING_WIDTHS`]).
fn cutting_insert(code: &str) -> Option<LatheCode> {
    let (kind, round, rest) = if let Some(rest) = code
        .strip_prefix("MGMN")
        .or_else(|| code.strip_prefix("MGGN"))
    {
        (CodeKind::Grooving, false, rest)
    } else if let Some(rest) = code.strip_prefix("MRMN") {
        (CodeKind::Grooving, true, rest)
    } else {
        (CodeKind::Parting, false, code.strip_prefix("SP")?)
    };
    let digits = rest.get(..3)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = digits.parse::<f64>().ok()?;
    let wide = width(number / 100.0)?;
    let wide = match kind {
        CodeKind::Parting => {
            let known = PARTING_WIDTHS.iter().find(|(size, _)| *size == number);
            known.map(|(_, wide)| *wide)
        }
        _ => Some(wide),
    };
    Some(LatheCode {
        width: wide,
        nose_radius: wide.filter(|_| round).map(|w| w / 2.0),
        ..LatheCode::new(kind)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> LatheCode {
        parse_lathe_code(text).unwrap_or_else(|| panic!("{text} is not read"))
    }

    #[test]
    fn grooving_holders_and_inserts() {
        let c = read("MGEHR 2020-3");
        assert_eq!((c.kind, c.hand), (CodeKind::Grooving, Some(Hand::Right)));
        assert_eq!(
            (c.inside, c.size, c.width),
            (Some(false), Some(20.0), Some(3.0))
        );
        assert_eq!(c.min_bore, None);
        // Case and spaces do not matter; a bar's smallest bore comes first.
        let c = read(" mgivl2520 - 2.5 ");
        assert_eq!((c.inside, c.hand), (Some(true), Some(Hand::Left)));
        assert_eq!(
            (c.min_bore, c.size, c.width),
            (Some(25.0), Some(20.0), Some(2.5))
        );
        // Not typed to the end: what is there.
        assert_eq!(read("MGEHR 2020").width, None);
        assert_eq!(read("MGMN150-G").width, Some(1.5));
        assert_eq!(read("MGMN300").nose_radius, None);
        assert_eq!(read("MRMN300").nose_radius, Some(1.5));
    }

    #[test]
    fn parting_blades_blocks_and_inserts() {
        let c = read("SPB26-3");
        assert_eq!((c.kind, c.width, c.size), (CodeKind::Parting, None, None));
        assert_eq!(read("SPB26-2 in SMBB2526 block").size, Some(25.0));
        assert_eq!(read("SMBB1626").size, Some(16.0));
        // The inserts' real widths; a size nobody measured has none, and nor
        // has the blade.
        for (code, wide) in [
            ("SP200", Some(2.2)),
            ("SP300", Some(3.1)),
            ("SP 400 NC3030", Some(4.1)),
            ("SPB26-3; SP300", Some(3.1)),
            ("SP500", None),
            ("SP160", None),
        ] {
            let c = read(code);
            assert_eq!((c.kind, c.width), (CodeKind::Parting, wide), "{code}");
            assert_eq!(c.nose_radius, None, "{code}");
        }
        // The holder says what the tool is.
        assert_eq!(read("SPB26-3; MGMN300").kind, CodeKind::Parting);
    }

    #[test]
    fn threading_holders_and_inserts() {
        let c = read("SEL 2525M16");
        assert_eq!((c.kind, c.hand), (CodeKind::Threading, Some(Hand::Left)));
        assert_eq!((c.inside, c.size, c.angle), (Some(false), Some(25.0), None));
        for bar in ["SNR0016Q16", "SIR 0016 Q16"] {
            let c = read(bar);
            assert_eq!((c.inside, c.size), (Some(true), Some(16.0)), "{bar}");
        }
        let c = read("16ER AG60");
        assert_eq!(
            (c.angle, c.full_profile, c.pitch),
            (Some(60.0), Some(false), None)
        );
        assert_eq!(
            (c.hand, c.inside, c.size),
            (Some(Hand::Right), Some(false), None)
        );
        assert_eq!(read("11IL A55").angle, Some(55.0));
        let c = read("16ER 1.5 ISO");
        assert_eq!(
            (c.angle, c.full_profile, c.pitch),
            (Some(60.0), Some(true), Some(1.5))
        );
        assert_eq!(read("16IR 14 W").angle, Some(55.0));
        assert_eq!(read("16IR 14 W").pitch, Some(25.4 / 14.0));
        assert_eq!(read("22ER 3 TR").angle, Some(30.0));
        // Its size and hand alone.
        assert_eq!(read("16ER").angle, None);
    }

    #[test]
    fn a_holder_and_its_insert_together() {
        let c = read("SNR0012M11; 11IR A60");
        assert_eq!((c.size, c.angle), (Some(12.0), Some(60.0)));
        let c = read("MGEHR 1616-2; MGMN200");
        assert_eq!((c.size, c.width), (Some(16.0), Some(2.0)));
        // Words beside a code are passed over.
        let c = read("SPB26-2 in SMBB1626 block; 2 mm parting insert");
        assert_eq!((c.size, c.width), (Some(16.0), None));
        // An inside insert in an outside holder, the wrong hand, a groover
        // with a threading insert.
        for wrong in [
            "SER 2020K16; 16IR AG60",
            "SER 2020K16; 16EL AG60",
            "MGEHR 2020-3; 16ER AG60",
        ] {
            assert_eq!(parse_lathe_code(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn other_texts_are_no_code() {
        for text in [
            "",
            " ",
            ";",
            "3 mm",
            "16",
            "99ER AG60",
            "MGEHR",
            "MGEHX 2020-3",
            "SPECIAL",
            "SP",
            "SPARE 300",
            "PCLNR 2525 M12",
            "CNMG 120408",
            "TOOL 5",
            "Größe 16",
            "SER",
            "SEL 2",
            "MGMN",
            "MGMN3",
        ] {
            assert_eq!(parse_lathe_code(text), None, "{text}");
        }
    }
}
