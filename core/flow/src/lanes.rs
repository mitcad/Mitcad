// SPDX-License-Identifier: MIT
//! Several cells' values side by side, so that the collision is written
//! once and the compiler turns it into the processor's vector
//! instructions.

use std::ops::{Add, Mul, Neg, Sub};

/// The cells collided at once.
pub const LANES: usize = 8;

/// A value of each of the cells.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(align(32))]
pub struct Lanes(pub [f32; LANES]);

impl Lanes {
    pub const ZERO: Self = Self([0.0; LANES]);

    #[inline(always)]
    pub fn all(value: f32) -> Self {
        Self([value; LANES])
    }

    /// Lane by lane. The other's lanes are borrowed: an array's iterator by
    /// value has a destructor, which stays a call in every operation in a
    /// build without link-time optimisation (the dev profile) and keeps the
    /// lanes out of the vector registers.
    #[inline(always)]
    fn with(self, other: Self, f: impl Fn(f32, f32) -> f32) -> Self {
        let mut out = self.0;
        for (a, b) in out.iter_mut().zip(&other.0) {
            *a = f(*a, *b);
        }
        Self(out)
    }

    /// `1 / self`, without materializing a vector for the scalar.
    #[inline(always)]
    pub fn inverse(self) -> Self {
        Self(std::array::from_fn(|index| 1.0 / self.0[index]))
    }

    /// `|self| / (|self| + limit)`.
    #[inline(always)]
    pub fn share(self, limit: f32) -> Self {
        let mut out = self.0;
        for v in &mut out {
            let size = v.abs();
            *v = size / (size + limit);
        }
        Self(out)
    }
}

impl Add for Lanes {
    type Output = Self;
    #[inline(always)]
    fn add(self, other: Self) -> Self {
        self.with(other, |a, b| a + b)
    }
}

impl Sub for Lanes {
    type Output = Self;
    #[inline(always)]
    fn sub(self, other: Self) -> Self {
        self.with(other, |a, b| a - b)
    }
}

impl Mul for Lanes {
    type Output = Self;
    #[inline(always)]
    fn mul(self, other: Self) -> Self {
        self.with(other, |a, b| a * b)
    }
}

impl Mul<Lanes> for f32 {
    type Output = Lanes;
    #[inline(always)]
    fn mul(self, other: Lanes) -> Lanes {
        Lanes(std::array::from_fn(|index| self * other.0[index]))
    }
}

impl Add<Lanes> for f32 {
    type Output = Lanes;
    #[inline(always)]
    fn add(self, other: Lanes) -> Lanes {
        Lanes(std::array::from_fn(|index| self + other.0[index]))
    }
}

impl Neg for Lanes {
    type Output = Self;
    #[inline(always)]
    fn neg(self) -> Self {
        Lanes(std::array::from_fn(|index| 0.0 - self.0[index]))
    }
}
