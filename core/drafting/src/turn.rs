// SPDX-License-Identifier: MIT
//! A turn in the plane, as a sheet's view of the model space is turned
//! (mitcad#6837): degrees counter-clockwise, the quarter turns exact, so
//! that a view turned by 90 degrees and back has the numbers it had.

use mitcad_geom2d::geometry::P2;

/// A turn about a point: its degrees counter-clockwise and what they do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    degrees: f64,
    cos: f64,
    sin: f64,
}

impl Default for Turn {
    fn default() -> Self {
        Self::NONE
    }
}

impl Turn {
    /// How far from a quarter turn an angle still is one, degrees.
    const QUARTER_TOLERANCE: f64 = 1e-6;

    pub const NONE: Turn = Turn {
        degrees: 0.0,
        cos: 1.0,
        sin: 0.0,
    };

    /// The turn by `degrees`; none for what is no number.
    pub fn of(degrees: f64) -> Turn {
        if !degrees.is_finite() {
            return Turn::NONE;
        }
        let quarters = (degrees / 90.0).round();
        if (degrees - 90.0 * quarters).abs() > Self::QUARTER_TOLERANCE {
            let (sin, cos) = degrees.to_radians().sin_cos();
            return Turn { degrees, cos, sin };
        }
        let (cos, sin) = match quarters.rem_euclid(4.0) as u8 {
            1 => (0.0, 1.0),
            2 => (-1.0, 0.0),
            3 => (0.0, -1.0),
            _ => (1.0, 0.0),
        };
        Turn {
            degrees: 90.0 * quarters,
            cos,
            sin,
        }
    }

    pub fn degrees(&self) -> f64 {
        self.degrees
    }

    pub fn radians(&self) -> f64 {
        self.degrees.to_radians()
    }

    /// Whether it turns nothing (a whole turn too).
    pub fn is_none(&self) -> bool {
        self.cos == 1.0
    }

    /// Whether it is a number of quarter turns: an upright rectangle stays
    /// upright.
    pub fn is_quarters(&self) -> bool {
        self.cos == 0.0 || self.sin == 0.0
    }

    /// Whether what was wide becomes high: nearer to one or three quarter
    /// turns than to none or two.
    pub fn swaps_sides(&self) -> bool {
        self.sin.abs() > self.cos.abs()
    }

    /// `v` turned about the origin.
    pub fn apply(&self, v: P2) -> P2 {
        if self.is_none() {
            return v;
        }
        [
            self.cos * v[0] - self.sin * v[1],
            self.sin * v[0] + self.cos * v[1],
        ]
    }

    /// `v` turned back.
    pub fn undo(&self, v: P2) -> P2 {
        if self.is_none() {
            return v;
        }
        [
            self.cos * v[0] + self.sin * v[1],
            self.cos * v[1] - self.sin * v[0],
        ]
    }

    /// The width and height of an upright box of `size` once turned
    /// ([`Self::swaps_sides`]); its own inverse.
    pub fn size(&self, size: P2) -> P2 {
        if self.swaps_sides() {
            [size[1], size[0]]
        } else {
            size
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarter_turns_are_exact_and_undone() {
        let v = [3.0, 1.0];
        for (degrees, turned) in [
            (0.0, [3.0, 1.0]),
            (90.0, [-1.0, 3.0]),
            (180.0, [-3.0, -1.0]),
            (-90.0, [1.0, -3.0]),
            (270.0, [1.0, -3.0]),
            (360.0, [3.0, 1.0]),
        ] {
            let turn = Turn::of(degrees);
            assert!(turn.is_quarters(), "{degrees}");
            assert_eq!(turn.apply(v), turned, "{degrees}");
            assert_eq!(turn.undo(turned), v, "{degrees}");
        }
        assert_eq!(Turn::of(90.0).size([3.0, 1.0]), [1.0, 3.0]);
        assert_eq!(Turn::of(180.0).size([3.0, 1.0]), [3.0, 1.0]);
        // What a file rounds is the quarter turn it stands for.
        assert_eq!(Turn::of(90.0 + 1e-9), Turn::of(90.0));
        assert!(Turn::of(360.0).is_none() && Turn::of(f64::NAN).is_none());
    }

    #[test]
    fn another_angle_is_no_quarter_turn() {
        let turn = Turn::of(30.0);
        assert!(!turn.is_quarters() && !turn.swaps_sides());
        let back = turn.undo(turn.apply([3.0, 1.0]));
        assert!((back[0] - 3.0).abs() < 1e-12 && (back[1] - 1.0).abs() < 1e-12);
        assert!(Turn::of(80.0).swaps_sides());
    }
}
