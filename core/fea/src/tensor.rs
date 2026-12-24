// SPDX-License-Identifier: MIT
//! Symmetric second-order tensors (stress and strain) and their derived
//! values: von Mises, principal values, Tresca.

use crate::linalg::symmetric_eigen;

/// A symmetric tensor by its components xx, yy, zz, xy, yz, zx (tensor
/// components: a strain's shear entries are half the engineering shear
/// strains).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SymTensor(pub [f64; 6]);

impl SymTensor {
    /// The full 3×3 matrix, row-major.
    pub fn matrix(&self) -> [f64; 9] {
        let [xx, yy, zz, xy, yz, zx] = self.0;
        [xx, xy, zx, xy, yy, yz, zx, yz, zz]
    }

    /// The trace.
    pub fn trace(&self) -> f64 {
        self.0[0] + self.0[1] + self.0[2]
    }

    /// The von Mises equivalent value,
    /// √(½((σx−σy)² + (σy−σz)² + (σz−σx)²) + 3(τxy² + τyz² + τzx²)).
    pub fn von_mises(&self) -> f64 {
        let [xx, yy, zz, xy, yz, zx] = self.0;
        (0.5 * ((xx - yy).powi(2) + (yy - zz).powi(2) + (zz - xx).powi(2))
            + 3.0 * (xy * xy + yz * yz + zx * zx))
            .max(0.0)
            .sqrt()
    }

    /// The principal values, largest first.
    pub fn principal(&self) -> [f64; 3] {
        let (values, _) = symmetric_eigen(&self.matrix(), 3);
        [values[2], values[1], values[0]]
    }

    /// The principal values (largest first) with their unit directions.
    pub fn principal_directions(&self) -> [(f64, [f64; 3]); 3] {
        let (values, vectors) = symmetric_eigen(&self.matrix(), 3);
        let pair = |i: usize| (values[i], [vectors[i][0], vectors[i][1], vectors[i][2]]);
        [pair(2), pair(1), pair(0)]
    }

    /// Tresca's equivalent value: the largest principal value minus the
    /// smallest.
    pub fn tresca(&self) -> f64 {
        let [first, _, third] = self.principal();
        first - third
    }

    /// The von Mises equivalent of a strain tensor (mitcad#5178):
    /// √(⅔ e′ᵢⱼ e′ᵢⱼ), e′ its deviatoric part (tensor shear components),
    /// so that a uniaxial plastic strain at constant volume gives itself.
    pub fn equivalent_strain(&self) -> f64 {
        let mean = self.trace() / 3.0;
        let [xx, yy, zz, xy, yz, zx] = self.0;
        let deviatoric = (xx - mean).powi(2)
            + (yy - mean).powi(2)
            + (zz - mean).powi(2)
            + 2.0 * (xy * xy + yz * yz + zx * zx);
        (2.0 / 3.0 * deviatoric).max(0.0).sqrt()
    }

    /// Adds `other` scaled by `factor`.
    pub fn add_scaled(&mut self, other: &SymTensor, factor: f64) {
        for (a, b) in self.0.iter_mut().zip(other.0) {
            *a += factor * b;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniaxial_and_shear() {
        let uniaxial = SymTensor([100.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert!((uniaxial.von_mises() - 100.0).abs() < 1e-12);
        assert!((uniaxial.tresca() - 100.0).abs() < 1e-12);
        let shear = SymTensor([0.0, 0.0, 0.0, 50.0, 0.0, 0.0]);
        assert!((shear.von_mises() - 50.0 * 3f64.sqrt()).abs() < 1e-9);
        let [s1, s2, s3] = shear.principal();
        assert!((s1 - 50.0).abs() < 1e-9 && s2.abs() < 1e-9 && (s3 + 50.0).abs() < 1e-9);
        assert!((shear.tresca() - 100.0).abs() < 1e-9);
    }
}
