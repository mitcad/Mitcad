// SPDX-License-Identifier: MIT
//! The names of ribs and the numbers of the structure's bodies
//! (`docs/wings.md`, "Rib keys", "Body numbers"): both say where a body
//! comes from, never its place in a list.

use std::fmt;
use std::str::FromStr;

use crate::spec::{Boundary, RibKey, RibOrigin};

/// The most ribs inside one stretch, its ends not counted.
pub const MAX_INSIDE: u32 = 399;
/// The greatest number of a rib group, a spar, a panel and an extra rib.
pub const MAX_GROUP: u32 = 999;
pub const MAX_SPAR: u32 = 499;
pub const MAX_PANEL: u32 = 499;
pub const MAX_EXTRA: u32 = 389;

const GROUP: u32 = 1_000_000;
const MIRRORED: u32 = 500_000;
const PANEL: u32 = 1000;
/// Added for the outer one of a doubled pair.
const SECOND: u32 = 400;
/// The first extra rib's number is one more.
const EXTRA: u32 = 10;
/// The tip's, among those without a panel.
const TIP: u32 = 1;

/// The first number of the parts beside ribs and spars, one class after the
/// other; every rib's is lower.
const PARTS: u32 = 1_000_000_000;
const CLASS: u32 = 100_000_000;
const PART_MIRRORED: u32 = 50_000_000;
const PART_NUMBER: u32 = 100_000;
const PART_PANEL: u32 = 100;
/// The greatest number of a part of one class.
pub const MAX_PART: u32 = 499;
/// The most bodies one part has in a panel.
pub const MAX_PIECE: u32 = 99;

/// What a part beside the ribs and the spars is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PartClass {
    /// Leading or trailing edge stock, `e1`.
    Edge,
    /// Sheeting or a shell, `k1`.
    Skin,
    /// A joint's joiner, sleeves and pins, `j1`.
    Joint,
    /// A control surface, `c1`, with its hinges.
    Control,
}

impl PartClass {
    pub const ALL: [Self; 4] = [Self::Edge, Self::Skin, Self::Joint, Self::Control];

    /// The letter of its ids.
    pub fn letter(self) -> char {
        match self {
            Self::Edge => 'e',
            Self::Skin => 'k',
            Self::Joint => 'j',
            Self::Control => 'c',
        }
    }

    fn index(self) -> u32 {
        match self {
            Self::Edge => 1,
            Self::Skin => 2,
            Self::Joint => 3,
            Self::Control => 4,
        }
    }
}

/// What a body of the structure is, from its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BodyOf {
    /// The one body of a joined structure, or its first one.
    Joined,
    Rib(RibKey),
    Spar {
        spar: u32,
        /// The panel's number; 0 for a spar of one body.
        panel: u32,
        mirrored: bool,
    },
    /// A part that is neither: its number in its class, the panel it is in
    /// (0: none of its own), and which of its bodies there.
    Part {
        class: PartClass,
        number: u32,
        panel: u32,
        piece: u32,
        mirrored: bool,
    },
}

/// `value` when it is one of 1 to `most`.
fn within(value: u32, most: u32) -> Option<u32> {
    (1..=most).contains(&value).then_some(value)
}

impl BodyOf {
    /// The number; an error in words for one that has none (a group, a
    /// panel, a rib or a spar over the greatest number).
    pub fn number(self) -> Result<u32, String> {
        self.numbered().ok_or_else(|| {
            "the wing structure has more rib groups, panels, ribs, spars or other parts than its \
             bodies can be numbered for"
                .to_owned()
        })
    }

    fn numbered(self) -> Option<u32> {
        let side = |mirrored: bool| if mirrored { MIRRORED } else { 0 };
        match self {
            Self::Joined => Some(0),
            Self::Part {
                class,
                number,
                panel,
                piece,
                mirrored,
            } => {
                let number = within(number, MAX_PART)?;
                let side = if mirrored { PART_MIRRORED } else { 0 };
                (panel <= MAX_PANEL && piece <= MAX_PIECE).then(|| {
                    PARTS
                        + class.index() * CLASS
                        + side
                        + number * PART_NUMBER
                        + panel * PART_PANEL
                        + piece
                })
            }
            Self::Spar {
                spar,
                panel,
                mirrored,
            } => {
                let spar = within(spar, MAX_SPAR)?;
                (panel <= MAX_PANEL).then(|| side(mirrored) + spar * PANEL + panel)
            }
            Self::Rib(key) => {
                let (panel, n) = match key.origin {
                    RibOrigin::Boundary(Boundary::Root) => (0, 0),
                    RibOrigin::Boundary(Boundary::Tip) => (0, TIP),
                    RibOrigin::Boundary(Boundary::Panel(panel)) => (within(panel, MAX_PANEL)?, 0),
                    RibOrigin::Inside { panel, n } => {
                        (within(panel, MAX_PANEL)?, within(n, MAX_INSIDE)?)
                    }
                    RibOrigin::Extra(x) => (0, EXTRA + within(x, MAX_EXTRA)?),
                };
                let second = if key.second { SECOND } else { 0 };
                Some(
                    within(key.group, MAX_GROUP)? * GROUP
                        + side(key.mirrored)
                        + panel * PANEL
                        + n
                        + second,
                )
            }
        }
    }

    /// What has this number; None for one no body has.
    pub fn from_number(number: u32) -> Option<Self> {
        if number == 0 {
            return Some(Self::Joined);
        }
        if let Some(rest) = number.checked_sub(PARTS) {
            let class = PartClass::ALL
                .into_iter()
                .find(|class| class.index() == rest / CLASS)?;
            let rest = rest % CLASS;
            let mirrored = rest >= PART_MIRRORED;
            let rest = rest % PART_MIRRORED;
            return Some(Self::Part {
                class,
                number: within(rest / PART_NUMBER, MAX_PART)?,
                panel: Some(rest % PART_NUMBER / PART_PANEL).filter(|p| *p <= MAX_PANEL)?,
                piece: rest % PART_PANEL,
                mirrored,
            });
        }
        let group = number / GROUP;
        let rest = number % GROUP;
        let mirrored = rest >= MIRRORED;
        let rest = rest % MIRRORED;
        let (high, low) = (rest / PANEL, rest % PANEL);
        if group == 0 {
            return within(high, MAX_SPAR)
                .filter(|_| low <= MAX_PANEL)
                .map(|spar| Self::Spar {
                    spar,
                    panel: low,
                    mirrored,
                });
        }
        let second = low >= SECOND;
        let n = if second { low - SECOND } else { low };
        let origin = match (high, n) {
            (0, 0) => RibOrigin::Boundary(Boundary::Root),
            (0, TIP) => RibOrigin::Boundary(Boundary::Tip),
            (0, x) => RibOrigin::Extra(within(x.checked_sub(EXTRA)?, MAX_EXTRA)?),
            (panel, 0) => RibOrigin::Boundary(Boundary::Panel(panel)),
            (panel, n) => RibOrigin::Inside {
                panel,
                n: within(n, MAX_INSIDE)?,
            },
        };
        Some(Self::Rib(RibKey {
            group: within(group, MAX_GROUP)?,
            origin,
            second,
            mirrored,
        }))
    }
}

impl RibKey {
    /// Whether what is said about this key is about the rib `other`: the
    /// same rib, on either half unless the key names the mirrored one.
    pub fn covers(&self, other: &Self) -> bool {
        self.group == other.group
            && self.origin == other.origin
            && self.second == other.second
            && (!self.mirrored || other.mirrored)
    }
}

impl fmt::Display for Boundary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Root => f.write_str("root"),
            Self::Tip => f.write_str("tip"),
            Self::Panel(panel) => write!(f, "p{panel}"),
        }
    }
}

impl fmt::Display for RibKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "r{}:", self.group)?;
        match self.origin {
            RibOrigin::Boundary(boundary) => write!(f, "{boundary}")?,
            RibOrigin::Inside { panel, n } => write!(f, "p{panel}.{n}")?,
            RibOrigin::Extra(number) => write!(f, "x{number}")?,
        }
        if self.second {
            f.write_str("+")?;
        }
        if self.mirrored {
            f.write_str(":m")?;
        }
        Ok(())
    }
}

/// The number after `prefix`: without a sign, spaces or leading zeros, from
/// 1 to `most`.
fn numbered(text: &str, prefix: &str, most: u32) -> Option<u32> {
    let digits = text.strip_prefix(prefix)?;
    if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    within(digits.parse().ok()?, most)
}

fn parse(text: &str) -> Option<RibKey> {
    let (group, rest) = text.split_once(':')?;
    let group = numbered(group, "r", MAX_GROUP)?;
    let (rest, mirrored) = match rest.strip_suffix(":m") {
        Some(rest) => (rest, true),
        None => (rest, false),
    };
    let (rest, second) = match rest.strip_suffix('+') {
        Some(rest) => (rest, true),
        None => (rest, false),
    };
    let origin = match rest {
        "root" => RibOrigin::Boundary(Boundary::Root),
        "tip" => RibOrigin::Boundary(Boundary::Tip),
        _ if rest.starts_with('x') => RibOrigin::Extra(numbered(rest, "x", MAX_EXTRA)?),
        _ => match rest.split_once('.') {
            Some((panel, n)) => RibOrigin::Inside {
                panel: numbered(panel, "p", MAX_PANEL)?,
                n: numbered(n, "", MAX_INSIDE)?,
            },
            None => RibOrigin::Boundary(Boundary::Panel(numbered(rest, "p", MAX_PANEL)?)),
        },
    };
    Some(RibKey {
        group,
        origin,
        second,
        mirrored,
    })
}

impl FromStr for RibKey {
    type Err = String;

    /// The error is for agents and files: a person never types a key.
    fn from_str(text: &str) -> Result<Self, String> {
        parse(text).ok_or_else(|| {
            format!(
                "\"{text}\" is not a rib: write r1:root, r1:tip, r1:p1, r1:p1.3 or r1:x1, with + \
                 for the outer one of a pair and :m for the mirrored half"
            )
        })
    }
}
