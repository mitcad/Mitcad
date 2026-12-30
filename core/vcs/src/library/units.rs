// SPDX-License-Identifier: MIT
//! Whether a component is metric or inch (mitcad#7713): what the pickers'
//! Units filter goes by (`docs/libraries.md`, "Metric and inch components").
//!
//! A component says it itself in the manifest's `unit_system`. Without the
//! field it is read from a clear sign alone, never from its name or its
//! shape: the standards it and its rows name (an ASME B18 standard is
//! inch, one of the metric fastener standards below metric) and the keyword
//! `inch`. No sign is no answer, and the filter shows such a component
//! always. So it does with piping: its inch sizes (G 1/2) are ordinary
//! where everything else is metric.

use serde::{Deserialize, Serialize};

use super::manifest::{Manifest, ManifestComponent};

/// The measures a component is made to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitSystem {
    Metric,
    Inch,
    /// Rows of both, or ordinary in both.
    Both,
}

impl UnitSystem {
    /// The one a manifest or MitCad Cloud names.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "metric" => Some(Self::Metric),
            "inch" => Some(Self::Inch),
            "both" => Some(Self::Both),
            _ => None,
        }
    }
}

/// A manifest's `unit_system`: any other value refuses the manifest with
/// the reason.
pub(super) fn unit_system_field<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<UnitSystem>, D::Error> {
    use serde::de::Error;
    let value = serde_json::Value::deserialize(d)?;
    match value.as_str().and_then(UnitSystem::named) {
        Some(system) => Ok(Some(system)),
        None => Err(D::Error::custom(format!(
            "unit_system is metric, inch or both, not {value}"
        ))),
    }
}

/// ISO's metric fasteners: screws, bolts, studs, nuts, washers, pins and
/// rivets.
const ISO_FASTENERS: &[u32] = &[
    1051, 1207, 1234, 1479, 1481, 1482, 1483, 1580, 2009, 2010, 2338, 2339, 2340, 2341, 2342, 4014,
    4015, 4016, 4017, 4018, 4026, 4027, 4028, 4029, 4032, 4033, 4034, 4035, 4036, 4161, 4162, 4762,
    4766, 7040, 7041, 7042, 7043, 7044, 7045, 7046, 7047, 7048, 7049, 7050, 7051, 7089, 7090, 7091,
    7092, 7093, 7094, 7379, 7380, 7411, 7412, 7413, 7414, 7415, 7416, 7434, 7435, 7436, 7719, 7720,
    8673, 8674, 8675, 8676, 8733, 8734, 8735, 8736, 8737, 8738, 8739, 8740, 8741, 8742, 8743, 8744,
    8745, 8746, 8747, 8748, 8750, 8751, 8752, 8765, 10509, 10510, 10511, 10512, 10513, 10642,
    10644, 10669, 10673, 12125, 12126, 12474, 13337, 14579, 14580, 14581, 14583, 14584, 14585,
    14586, 14587, 15071, 15072, 15480, 15481, 15482, 15483, 15973, 15974, 15975, 15976, 15977,
    15978, 15979, 15980, 15981, 15982, 15983, 15984, 21670,
];

/// The same of DIN.
const DIN_FASTENERS: &[u32] = &[
    1, 7, 84, 85, 94, 95, 96, 97, 124, 125, 126, 127, 128, 137, 186, 188, 261, 315, 316, 404, 417,
    427, 433, 434, 435, 436, 438, 439, 440, 444, 464, 466, 467, 478, 479, 480, 529, 551, 553, 555,
    557, 558, 561, 562, 564, 571, 580, 582, 601, 603, 604, 605, 607, 608, 609, 610, 653, 660, 661,
    912, 913, 914, 915, 916, 917, 921, 923, 928, 929, 931, 933, 934, 935, 936, 937, 938, 939, 960,
    961, 963, 964, 965, 966, 967, 968, 971, 972, 975, 976, 979, 980, 982, 985, 986, 1440, 1441,
    1444, 1445, 1471, 1472, 1473, 1474, 1475, 1476, 1477, 1481, 1587, 1624, 6325, 6330, 6331, 6334,
    6340, 6379, 6797, 6798, 6900, 6902, 6912, 6914, 6915, 6916, 6921, 6922, 6923, 6925, 6926, 6927,
    7337, 7343, 7346, 7349, 7500, 7504, 7513, 7516, 7971, 7972, 7973, 7976, 7977, 7978, 7979, 7980,
    7981, 7982, 7983, 7984, 7985, 7989, 7990, 7991, 7996, 7997, 7999, 9021, 25201,
];

/// The European standards of fasteners that are no ISO's.
const EN_FASTENERS: &[u32] = &[1661, 1662, 1663, 1664, 1665, 1666, 1667, 14399, 15048];

/// Pipes, their fittings and their threads: ISO, DIN, EN and ASME.
const ISO_PIPING: &[u32] = &[7, 49, 228, 1127, 4144, 4200, 6708];
const DIN_PIPING: &[u32] = &[259, 431, 2999];
const EN_PIPING: &[u32] = &[
    1057, 1092, 1254, 10216, 10217, 10220, 10226, 10241, 10242, 10253, 10255,
];
const ASME_PIPING: &[&str] = &["B1.20", "B16", "B36"];

/// Words of a component's keywords and groups that make it piping.
const PIPING_WORDS: &[&str] = &["pipe", "pipes", "pipework", "piping", "plumbing"];

/// What one standard says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sign {
    Metric,
    Inch,
    Piping,
    /// Another standard of a body that writes metric ones.
    MetricBody,
    None,
}

/// Whether the standard's number starts with `prefix` as a whole part:
/// `B18` is of `B18.2.1` and `B18`, not of `B181`.
fn numbered(number: &str, prefix: &str) -> bool {
    number
        .strip_prefix(prefix)
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()))
}

/// One standard as people write it: `ISO 4762`, `DIN EN ISO 7380-1`,
/// `DIN 912`, `EN 24017`, `ASME B18.2.1`.
fn sign_of(standard: &str) -> Sign {
    let text = standard.to_ascii_uppercase();
    let mut rest = text.as_str();
    // The bodies before the number; the last one's number it is.
    let (mut american, mut last) = (false, "");
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '-');
        let end = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let word = &rest[..end];
        match word {
            "ASME" | "ANSI" => american = true,
            "ISO" | "DIN" | "EN" => last = word,
            // A country's own edition of one of those.
            "BS" | "NF" | "SFS" | "SS" | "UNI" => {}
            _ => break,
        }
        rest = &rest[end..];
    }
    if american {
        let number = rest
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
            .next()
            .unwrap_or("");
        if numbered(number, "B18") {
            // The metric ones of the series end in M: B18.2.3.1M.
            return if number.ends_with('M') {
                Sign::Metric
            } else {
                Sign::Inch
            };
        }
        if ASME_PIPING.iter().any(|prefix| numbered(number, prefix)) {
            return Sign::Piping;
        }
        return Sign::None;
    }
    if last.is_empty() {
        return Sign::None;
    }
    let digits = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let Ok(number) = rest[..digits].parse::<u32>() else {
        return Sign::MetricBody;
    };
    let (fasteners, piping) = match last {
        "ISO" => (ISO_FASTENERS, ISO_PIPING),
        "DIN" => (DIN_FASTENERS, DIN_PIPING),
        _ => (EN_FASTENERS, EN_PIPING),
    };
    // An ISO standard's old European number: EN 24017 is ISO 4017.
    let old = last == "EN" && number > 20000 && ISO_FASTENERS.contains(&(number - 20000));
    if fasteners.contains(&number) || old {
        Sign::Metric
    } else if piping.contains(&number) {
        Sign::Piping
    } else {
        Sign::MetricBody
    }
}

fn is_piping_word(text: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric())
        .any(|word| PIPING_WORDS.iter().any(|w| w.eq_ignore_ascii_case(word)))
}

/// What a component that does not say its system is, from its clear signs:
/// the `standards` it names (each text may name several, `ISO 4762 /
/// DIN 912`), its `keywords` and the names of its `groups`. None: not
/// known, or piping.
pub fn unit_system_from_signs<'a>(
    standards: impl IntoIterator<Item = &'a str>,
    keywords: impl IntoIterator<Item = &'a str>,
    groups: impl IntoIterator<Item = &'a str>,
) -> Option<UnitSystem> {
    let (mut metric, mut inch, mut metric_body) = (false, false, false);
    for text in standards {
        for standard in text.split(['/', ',', ';']) {
            match sign_of(standard) {
                Sign::Metric => metric = true,
                Sign::Inch => inch = true,
                Sign::Piping => return None,
                Sign::MetricBody => metric_body = true,
                Sign::None => {}
            }
        }
    }
    let mut keyword = false;
    for word in keywords {
        if is_piping_word(word) {
            return None;
        }
        keyword |= word.trim().eq_ignore_ascii_case("inch");
    }
    if groups.into_iter().any(is_piping_word) {
        return None;
    }
    // The keyword beside another ISO, DIN or EN standard is no clear sign:
    // a tube to an EN standard that takes inch sizes too.
    inch |= keyword && !metric_body;
    match (metric, inch) {
        (true, true) => Some(UnitSystem::Both),
        (true, false) => Some(UnitSystem::Metric),
        (false, true) => Some(UnitSystem::Inch),
        (false, false) => None,
    }
}

impl Manifest {
    /// Whether a component is metric or inch: piping is for both, else its
    /// own `unit_system`, else its clear signs; None when not known.
    pub fn unit_system_of(&self, component: &ManifestComponent) -> Option<UnitSystem> {
        if component.piping.is_some() {
            return Some(UnitSystem::Both);
        }
        if component.unit_system.is_some() {
            return component.unit_system;
        }
        let rows = component.row_standards(&[]);
        let groups = self.component_groups(component);
        unit_system_from_signs(
            std::iter::once(component.standard.as_str()).chain(rows.iter().map(String::as_str)),
            component.keywords.iter().map(String::as_str),
            groups
                .iter()
                .flat_map(|group| group.names.iter().map(String::as_str)),
        )
    }
}
