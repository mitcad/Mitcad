// SPDX-License-Identifier: MIT
//! The Manufacturing Check's limits (mitcad#7292): each with its name in
//! files, commands and answers, its label, what kind of number it is and
//! its default. A limit's value comes from what the design has (its Sheet
//! Rules, its Plastic Rule, its printer, the tool libraries), else the
//! default; the user's own value for the check wins over both.

/// Which way of making a limit belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitGroup {
    Sheet,
    Milling,
    Printing,
    Molding,
}

/// What a limit counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitUnit {
    /// Millimetres.
    Length,
    /// Degrees.
    Angle,
    /// A plain number: a ratio.
    Number,
    /// A whole number.
    Count,
}

impl LimitUnit {
    pub fn word(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::Angle => "angle",
            Self::Number => "number",
            Self::Count => "count",
        }
    }
}

/// One limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limit {
    pub key: &'static str,
    pub label: &'static str,
    pub group: LimitGroup,
    pub unit: LimitUnit,
    /// None: the check leaves it out unless the design or the user gives
    /// one, or the default follows something else (said in `follows`).
    pub default: Option<f64>,
}

const fn limit(
    key: &'static str,
    label: &'static str,
    group: LimitGroup,
    unit: LimitUnit,
    default: Option<f64>,
) -> Limit {
    Limit {
        key,
        label,
        group,
        unit,
        default,
    }
}

/// Every limit, in the order the panel lists them.
pub const LIMITS: [Limit; 25] = [
    limit(
        "hole_to_bend",
        "Hole to Bend",
        LimitGroup::Sheet,
        LimitUnit::Length,
        None,
    ),
    limit(
        "hole_to_edge",
        "Hole to Edge",
        LimitGroup::Sheet,
        LimitUnit::Length,
        None,
    ),
    limit(
        "smallest_hole",
        "Smallest Hole",
        LimitGroup::Sheet,
        LimitUnit::Length,
        None,
    ),
    limit(
        "smallest_web",
        "Smallest Web",
        LimitGroup::Sheet,
        LimitUnit::Length,
        None,
    ),
    limit(
        "bend_radius",
        "Smallest Bend Radius",
        LimitGroup::Sheet,
        LimitUnit::Length,
        None,
    ),
    limit(
        "blank_width",
        "Largest Blank Width",
        LimitGroup::Sheet,
        LimitUnit::Length,
        None,
    ),
    limit(
        "blank_length",
        "Largest Blank Length",
        LimitGroup::Sheet,
        LimitUnit::Length,
        None,
    ),
    limit(
        "longest_bend",
        "Longest Bend",
        LimitGroup::Sheet,
        LimitUnit::Length,
        None,
    ),
    limit(
        "smallest_cutter",
        "Smallest Cutter",
        LimitGroup::Milling,
        LimitUnit::Length,
        Some(3.0),
    ),
    limit(
        "depth_to_diameter",
        "Depth to Diameter",
        LimitGroup::Milling,
        LimitUnit::Number,
        Some(4.0),
    ),
    limit(
        "hole_depth_ratio",
        "Hole Depth to Diameter",
        LimitGroup::Milling,
        LimitUnit::Number,
        Some(10.0),
    ),
    limit(
        "milled_wall",
        "Thinnest Wall",
        LimitGroup::Milling,
        LimitUnit::Length,
        None,
    ),
    limit(
        "setups",
        "Most Setups",
        LimitGroup::Milling,
        LimitUnit::Count,
        Some(3.0),
    ),
    limit(
        "nozzle",
        "Nozzle Diameter",
        LimitGroup::Printing,
        LimitUnit::Length,
        Some(0.4),
    ),
    limit(
        "overhang_angle",
        "Overhang Angle",
        LimitGroup::Printing,
        LimitUnit::Angle,
        Some(45.0),
    ),
    limit(
        "printed_wall",
        "Thinnest Wall",
        LimitGroup::Printing,
        LimitUnit::Length,
        None,
    ),
    limit(
        "printed_gap",
        "Narrowest Gap",
        LimitGroup::Printing,
        LimitUnit::Length,
        None,
    ),
    limit(
        "printed_hole",
        "Smallest Hole or Slot",
        LimitGroup::Printing,
        LimitUnit::Length,
        None,
    ),
    limit(
        "bed_height_ratio",
        "Height to Bed Contact",
        LimitGroup::Printing,
        LimitUnit::Number,
        Some(8.0),
    ),
    limit(
        "smallest_draft",
        "Smallest Draft",
        LimitGroup::Molding,
        LimitUnit::Angle,
        Some(1.0),
    ),
    limit(
        "smallest_wall",
        "Smallest Wall",
        LimitGroup::Molding,
        LimitUnit::Length,
        Some(0.8),
    ),
    limit(
        "largest_wall",
        "Largest Wall",
        LimitGroup::Molding,
        LimitUnit::Length,
        Some(4.0),
    ),
    limit(
        "nominal_wall",
        "Wall Thickness",
        LimitGroup::Molding,
        LimitUnit::Length,
        None,
    ),
    limit(
        "sink_ratio",
        "Thick Place to Wall",
        LimitGroup::Molding,
        LimitUnit::Number,
        Some(1.5),
    ),
    limit(
        "flange_ratio",
        "Shortest Flange",
        LimitGroup::Sheet,
        LimitUnit::Number,
        Some(2.5),
    ),
];

/// A limit by its key.
pub fn limit_of(key: &str) -> Option<&'static Limit> {
    LIMITS.iter().find(|l| l.key == key)
}

/// Checks a limit's value as a user gives it: a size, a ratio or a count is
/// more than nothing, an angle from 0 up to 89 degrees.
pub fn check_limit(key: &str, value: f64) -> Result<(), String> {
    let Some(limit) = limit_of(key) else {
        let all: Vec<&str> = LIMITS.iter().map(|l| l.key).collect();
        return Err(format!(
            "there is no such limit of the manufacturing check; the limits are {}",
            all.join(", ")
        ));
    };
    let good = value.is_finite()
        && match limit.unit {
            LimitUnit::Length => value > 0.0 && value <= 100_000.0,
            LimitUnit::Number => value > 0.0 && value <= 1000.0,
            LimitUnit::Angle => (0.0..=89.0).contains(&value),
            LimitUnit::Count => (1.0..=100.0).contains(&value) && value.fract() == 0.0,
        };
    if good {
        return Ok(());
    }
    Err(match limit.unit {
        LimitUnit::Angle => format!("{} is from 0° to 89°", limit.label),
        LimitUnit::Count => format!("{} is a whole number from 1 to 100", limit.label),
        _ => format!("{} must be more than 0", limit.label),
    })
}
