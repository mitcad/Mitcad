// SPDX-License-Identifier: MIT
//! Hash maps keyed by a mesh's own numbers (points, pairs of points, grid
//! cells): the surface's sizing looks its edges up millions of times, and
//! the standard library's hash, made to withstand chosen keys, was a large
//! part of each look-up (mitcad#5585). The maps are only looked up, or
//! their keys sorted before use, so the order of iteration never reaches a
//! mesh.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// A multiplicative hash of the integers written to it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct IdHasher(u64);

impl IdHasher {
    fn mix(&mut self, x: u64) {
        // 2^64 over the golden ratio, odd.
        self.0 = (self.0.rotate_left(23) ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        // The product's high bits depend on every bit of the key, its low
        // ones, which choose the bucket, only on the low ones.
        self.0 ^ (self.0 >> 32)
    }

    fn write(&mut self, bytes: &[u8]) {
        // Arrays of numbers come as their bytes: eight at a time.
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.mix(u64::from_le_bytes(word));
        }
    }

    fn write_u32(&mut self, x: u32) {
        self.mix(u64::from(x));
    }

    fn write_u64(&mut self, x: u64) {
        self.mix(x);
    }

    fn write_i64(&mut self, x: i64) {
        self.mix(x as u64);
    }

    fn write_usize(&mut self, x: usize) {
        self.mix(x as u64);
    }
}

pub(crate) type IdMap<K, V> = HashMap<K, V, BuildHasherDefault<IdHasher>>;
pub(crate) type IdSet<K> = HashSet<K, BuildHasherDefault<IdHasher>>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::BuildHasher;

    /// The pairs of a surface's edges spread over the buckets: no low byte
    /// of the hash holds more than four times its share.
    #[test]
    fn edges_spread_over_the_buckets() {
        let build = BuildHasherDefault::<IdHasher>::default();
        let mut buckets = [0usize; 256];
        let mut count = 0;
        for a in 0..256_u32 {
            for step in [1, 2, 255, 256] {
                buckets[(build.hash_one((a, a + step)) & 255) as usize] += 1;
                count += 1;
            }
        }
        assert!(buckets.iter().all(|n| n * 256 <= 4 * count), "{buckets:?}");
    }
}
