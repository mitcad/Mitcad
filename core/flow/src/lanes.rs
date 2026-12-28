// SPDX-License-Identifier: MIT
//! Several cells' values side by side, so that the collision is written
//! once and runs in the processor's vector registers.
//!
//! The registers are named here ([`Eight`]) and not left to the compiler to
//! find: a build without link-time optimisation (the dev profile, which every
//! check's tests and the app's Debug build run) kept lanes written as loops
//! over arrays in memory, with a call in each operation, and stepped some
//! 0.5 million cells a second on a core (mitcad#6588). Every kind of register
//! rounds each operation alike and none joins two of them (no fused multiply
//! and add), so a flow is the same to the last bit on every processor.

use std::ops::{Add, Mul, Neg, Sub};

/// The cells collided at once.
pub const LANES: usize = 8;

/// Eight values in the processor's registers, the operations lane by lane.
/// All are `#[inline(always)]`, so that they are compiled with what the
/// function around them may use (`cpu::step_wide`).
pub trait Eight: Copy {
    fn all(value: f32) -> Self;
    fn load(from: &[f32; LANES]) -> Self;
    fn store(self, to: &mut [f32; LANES]);
    fn plus(self, other: Self) -> Self;
    fn minus(self, other: Self) -> Self;
    fn times(self, other: Self) -> Self;
    fn over(self, other: Self) -> Self;
    /// Each value without its sign.
    fn size(self) -> Self;
    /// `yes` where the value is at most `other`'s, else `no`.
    fn up_to(self, other: Self, yes: Self, no: Self) -> Self;
}

/// The registers every processor of the kind has.
#[cfg(target_arch = "x86_64")]
pub type Base = sse::Halves;
#[cfg(target_arch = "aarch64")]
pub type Base = neon::Halves;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
pub type Base = plain::Array;

#[cfg(target_arch = "x86_64")]
pub use avx::Whole as Wide;

/// Two registers of four, which every x86-64 processor has (SSE).
#[cfg(target_arch = "x86_64")]
mod sse {
    use std::arch::x86_64::{
        __m128, _mm_add_ps, _mm_and_ps, _mm_andnot_ps, _mm_cmple_ps, _mm_div_ps, _mm_loadu_ps,
        _mm_mul_ps, _mm_or_ps, _mm_set1_ps, _mm_storeu_ps, _mm_sub_ps,
    };

    use super::{Eight, LANES};

    #[derive(Clone, Copy)]
    pub struct Halves(__m128, __m128);

    // SAFETY, of every block below: SSE is part of x86-64, and the places
    // read and written lie in the arrays of eight.
    impl Eight for Halves {
        #[inline(always)]
        fn all(value: f32) -> Self {
            let four = unsafe { _mm_set1_ps(value) };
            Self(four, four)
        }

        #[inline(always)]
        fn load(from: &[f32; LANES]) -> Self {
            let at = from.as_ptr();
            unsafe { Self(_mm_loadu_ps(at), _mm_loadu_ps(at.add(4))) }
        }

        #[inline(always)]
        fn store(self, to: &mut [f32; LANES]) {
            let at = to.as_mut_ptr();
            unsafe {
                _mm_storeu_ps(at, self.0);
                _mm_storeu_ps(at.add(4), self.1);
            }
        }

        #[inline(always)]
        fn plus(self, other: Self) -> Self {
            unsafe { Self(_mm_add_ps(self.0, other.0), _mm_add_ps(self.1, other.1)) }
        }

        #[inline(always)]
        fn minus(self, other: Self) -> Self {
            unsafe { Self(_mm_sub_ps(self.0, other.0), _mm_sub_ps(self.1, other.1)) }
        }

        #[inline(always)]
        fn times(self, other: Self) -> Self {
            unsafe { Self(_mm_mul_ps(self.0, other.0), _mm_mul_ps(self.1, other.1)) }
        }

        #[inline(always)]
        fn over(self, other: Self) -> Self {
            unsafe { Self(_mm_div_ps(self.0, other.0), _mm_div_ps(self.1, other.1)) }
        }

        #[inline(always)]
        fn size(self) -> Self {
            unsafe {
                let sign = _mm_set1_ps(-0.0);
                Self(_mm_andnot_ps(sign, self.0), _mm_andnot_ps(sign, self.1))
            }
        }

        #[inline(always)]
        fn up_to(self, other: Self, yes: Self, no: Self) -> Self {
            unsafe {
                let (a, b) = (_mm_cmple_ps(self.0, other.0), _mm_cmple_ps(self.1, other.1));
                Self(
                    _mm_or_ps(_mm_and_ps(a, yes.0), _mm_andnot_ps(a, no.0)),
                    _mm_or_ps(_mm_and_ps(b, yes.1), _mm_andnot_ps(b, no.1)),
                )
            }
        }
    }
}

/// One register of eight (AVX), which nearly every x86-64 processor has:
/// used only where the processor was asked (`cpu::step_part`).
#[cfg(target_arch = "x86_64")]
mod avx {
    use std::arch::x86_64::{
        __m256, _CMP_LE_OQ, _mm256_add_ps, _mm256_andnot_ps, _mm256_blendv_ps, _mm256_cmp_ps,
        _mm256_div_ps, _mm256_loadu_ps, _mm256_mul_ps, _mm256_set1_ps, _mm256_storeu_ps,
        _mm256_sub_ps,
    };

    use super::{Eight, LANES};

    #[derive(Clone, Copy)]
    pub struct Whole(__m256);

    // SAFETY, of every block below: the caller has found AVX, and the places
    // read and written lie in the arrays of eight.
    impl Eight for Whole {
        #[inline(always)]
        fn all(value: f32) -> Self {
            Self(unsafe { _mm256_set1_ps(value) })
        }

        #[inline(always)]
        fn load(from: &[f32; LANES]) -> Self {
            Self(unsafe { _mm256_loadu_ps(from.as_ptr()) })
        }

        #[inline(always)]
        fn store(self, to: &mut [f32; LANES]) {
            unsafe { _mm256_storeu_ps(to.as_mut_ptr(), self.0) }
        }

        #[inline(always)]
        fn plus(self, other: Self) -> Self {
            Self(unsafe { _mm256_add_ps(self.0, other.0) })
        }

        #[inline(always)]
        fn minus(self, other: Self) -> Self {
            Self(unsafe { _mm256_sub_ps(self.0, other.0) })
        }

        #[inline(always)]
        fn times(self, other: Self) -> Self {
            Self(unsafe { _mm256_mul_ps(self.0, other.0) })
        }

        #[inline(always)]
        fn over(self, other: Self) -> Self {
            Self(unsafe { _mm256_div_ps(self.0, other.0) })
        }

        #[inline(always)]
        fn size(self) -> Self {
            Self(unsafe { _mm256_andnot_ps(_mm256_set1_ps(-0.0), self.0) })
        }

        #[inline(always)]
        fn up_to(self, other: Self, yes: Self, no: Self) -> Self {
            Self(unsafe {
                let least = _mm256_cmp_ps::<_CMP_LE_OQ>(self.0, other.0);
                _mm256_blendv_ps(no.0, yes.0, least)
            })
        }
    }
}

/// Two registers of four, which every 64-bit ARM processor has (NEON).
#[cfg(target_arch = "aarch64")]
mod neon {
    use std::arch::aarch64::{
        float32x4_t, vabsq_f32, vaddq_f32, vbslq_f32, vcleq_f32, vdivq_f32, vdupq_n_f32, vld1q_f32,
        vmulq_f32, vst1q_f32, vsubq_f32,
    };

    use super::{Eight, LANES};

    #[derive(Clone, Copy)]
    pub struct Halves(float32x4_t, float32x4_t);

    // SAFETY, of every block below: NEON is part of the targets built for,
    // and the places read and written lie in the arrays of eight.
    impl Eight for Halves {
        #[inline(always)]
        fn all(value: f32) -> Self {
            let four = unsafe { vdupq_n_f32(value) };
            Self(four, four)
        }

        #[inline(always)]
        fn load(from: &[f32; LANES]) -> Self {
            let at = from.as_ptr();
            unsafe { Self(vld1q_f32(at), vld1q_f32(at.add(4))) }
        }

        #[inline(always)]
        fn store(self, to: &mut [f32; LANES]) {
            let at = to.as_mut_ptr();
            unsafe {
                vst1q_f32(at, self.0);
                vst1q_f32(at.add(4), self.1);
            }
        }

        #[inline(always)]
        fn plus(self, other: Self) -> Self {
            unsafe { Self(vaddq_f32(self.0, other.0), vaddq_f32(self.1, other.1)) }
        }

        #[inline(always)]
        fn minus(self, other: Self) -> Self {
            unsafe { Self(vsubq_f32(self.0, other.0), vsubq_f32(self.1, other.1)) }
        }

        #[inline(always)]
        fn times(self, other: Self) -> Self {
            unsafe { Self(vmulq_f32(self.0, other.0), vmulq_f32(self.1, other.1)) }
        }

        #[inline(always)]
        fn over(self, other: Self) -> Self {
            unsafe { Self(vdivq_f32(self.0, other.0), vdivq_f32(self.1, other.1)) }
        }

        #[inline(always)]
        fn size(self) -> Self {
            unsafe { Self(vabsq_f32(self.0), vabsq_f32(self.1)) }
        }

        #[inline(always)]
        fn up_to(self, other: Self, yes: Self, no: Self) -> Self {
            unsafe {
                Self(
                    vbslq_f32(vcleq_f32(self.0, other.0), yes.0, no.0),
                    vbslq_f32(vcleq_f32(self.1, other.1), yes.1, no.1),
                )
            }
        }
    }
}

/// No registers named: for other processors, and what the tests hold the
/// registers to.
#[cfg(any(test, not(any(target_arch = "x86_64", target_arch = "aarch64"))))]
pub mod plain {
    use super::{Eight, LANES};

    #[derive(Clone, Copy)]
    pub struct Array([f32; LANES]);

    impl Array {
        #[inline(always)]
        fn with(self, other: Self, f: impl Fn(f32, f32) -> f32) -> Self {
            Self(std::array::from_fn(|k| f(self.0[k], other.0[k])))
        }
    }

    impl Eight for Array {
        #[inline(always)]
        fn all(value: f32) -> Self {
            Self([value; LANES])
        }

        #[inline(always)]
        fn load(from: &[f32; LANES]) -> Self {
            Self(*from)
        }

        #[inline(always)]
        fn store(self, to: &mut [f32; LANES]) {
            *to = self.0;
        }

        #[inline(always)]
        fn plus(self, other: Self) -> Self {
            self.with(other, |a, b| a + b)
        }

        #[inline(always)]
        fn minus(self, other: Self) -> Self {
            self.with(other, |a, b| a - b)
        }

        #[inline(always)]
        fn times(self, other: Self) -> Self {
            self.with(other, |a, b| a * b)
        }

        #[inline(always)]
        fn over(self, other: Self) -> Self {
            self.with(other, |a, b| a / b)
        }

        #[inline(always)]
        fn size(self) -> Self {
            self.with(self, |a, _| a.abs())
        }

        #[inline(always)]
        fn up_to(self, other: Self, yes: Self, no: Self) -> Self {
            Self(std::array::from_fn(|k| {
                if self.0[k] <= other.0[k] {
                    yes.0[k]
                } else {
                    no.0[k]
                }
            }))
        }
    }
}

/// A value of each of the cells, written with the usual signs.
#[derive(Clone, Copy)]
pub struct Lanes<V>(V);

impl<V: Eight> Lanes<V> {
    #[inline(always)]
    pub fn zero() -> Self {
        Self(V::all(0.0))
    }

    /// The same value for each cell.
    #[inline(always)]
    pub fn all(value: f32) -> Self {
        Self(V::all(value))
    }

    #[inline(always)]
    pub fn load(from: &[f32; LANES]) -> Self {
        Self(V::load(from))
    }

    #[inline(always)]
    pub fn store(self, to: &mut [f32; LANES]) {
        self.0.store(to);
    }

    /// Each cell's value.
    #[inline(always)]
    pub fn values(self) -> [f32; LANES] {
        let mut out = [0.0; LANES];
        self.0.store(&mut out);
        out
    }

    /// `1 / self`.
    #[inline(always)]
    pub fn inverse(self) -> Self {
        Self(V::all(1.0).over(self.0))
    }

    /// `|self| / (|self| + limit)`.
    #[inline(always)]
    pub fn share(self, limit: f32) -> Self {
        let size = self.0.size();
        Self(size.over(size.plus(V::all(limit))))
    }

    /// `self / other`.
    #[inline(always)]
    pub fn over(self, other: Self) -> Self {
        Self(self.0.over(other.0))
    }

    /// `|self|`.
    #[inline(always)]
    pub fn size(self) -> Self {
        Self(self.0.size())
    }

    /// `yes` where the cell's value is at most `other`'s, else `no`.
    #[inline(always)]
    pub fn up_to(self, other: Self, yes: Self, no: Self) -> Self {
        Self(self.0.up_to(other.0, yes.0, no.0))
    }

    /// The smaller of two values.
    #[inline(always)]
    pub fn least(self, other: Self) -> Self {
        self.up_to(other, self, other)
    }
}

impl<V: Eight> Add for Lanes<V> {
    type Output = Self;
    #[inline(always)]
    fn add(self, other: Self) -> Self {
        Self(self.0.plus(other.0))
    }
}

impl<V: Eight> Sub for Lanes<V> {
    type Output = Self;
    #[inline(always)]
    fn sub(self, other: Self) -> Self {
        Self(self.0.minus(other.0))
    }
}

impl<V: Eight> Mul for Lanes<V> {
    type Output = Self;
    #[inline(always)]
    fn mul(self, other: Self) -> Self {
        Self(self.0.times(other.0))
    }
}

impl<V: Eight> Mul<Lanes<V>> for f32 {
    type Output = Lanes<V>;
    #[inline(always)]
    fn mul(self, other: Lanes<V>) -> Lanes<V> {
        Lanes(V::all(self).times(other.0))
    }
}

impl<V: Eight> Add<Lanes<V>> for f32 {
    type Output = Lanes<V>;
    #[inline(always)]
    fn add(self, other: Lanes<V>) -> Lanes<V> {
        Lanes(V::all(self).plus(other.0))
    }
}

impl<V: Eight> Neg for Lanes<V> {
    type Output = Self;
    #[inline(always)]
    fn neg(self) -> Self {
        Self(V::all(0.0).minus(self.0))
    }
}
