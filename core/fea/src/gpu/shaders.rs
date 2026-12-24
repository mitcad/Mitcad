// SPDX-License-Identifier: MIT
//! The GPU backend's compute shaders (WGSL, `shaders/*.wgsl`), one module
//! per kernel after the common header (`shaders/header.wgsl`). Every
//! kernel reads its sizes and coefficients from the uniform `params`
//! (binding 0) and runs 256 invocations per workgroup; a kernel over more
//! workgroups than a dimension holds is dispatched over two dimensions.

const HEADER: &str = include_str!("shaders/header.wgsl");

/// The kernels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kernel {
    Spmv,
    Chebyshev,
    Jacobi,
    Fill,
    CgXr,
    CgP,
    Dot,
    Scalar,
    Dense,
    Voxel,
}

impl Kernel {
    /// Every kernel, in the order of their pipelines.
    pub(super) const ALL: [Kernel; 10] = [
        Kernel::Spmv,
        Kernel::Chebyshev,
        Kernel::Jacobi,
        Kernel::Fill,
        Kernel::CgXr,
        Kernel::CgP,
        Kernel::Dot,
        Kernel::Scalar,
        Kernel::Dense,
        Kernel::Voxel,
    ];

    /// The kernel's source with the common header.
    pub(super) fn source(self) -> String {
        let body = match self {
            Kernel::Spmv => include_str!("shaders/spmv.wgsl"),
            Kernel::Chebyshev => include_str!("shaders/chebyshev.wgsl"),
            Kernel::Jacobi => include_str!("shaders/jacobi.wgsl"),
            Kernel::Fill => include_str!("shaders/fill.wgsl"),
            Kernel::CgXr => include_str!("shaders/cg_xr.wgsl"),
            Kernel::CgP => include_str!("shaders/cg_p.wgsl"),
            Kernel::Dot => include_str!("shaders/dot.wgsl"),
            Kernel::Scalar => include_str!("shaders/scalar.wgsl"),
            Kernel::Dense => include_str!("shaders/dense.wgsl"),
            Kernel::Voxel => include_str!("shaders/voxel.wgsl"),
        };
        format!("{HEADER}\n{body}")
    }

    /// Its name for the device's reports (one word).
    pub(super) fn label(self) -> &'static str {
        match self {
            Kernel::Spmv => "fea_spmv",
            Kernel::Chebyshev => "fea_chebyshev",
            Kernel::Jacobi => "fea_jacobi",
            Kernel::Fill => "fea_fill",
            Kernel::CgXr => "fea_cg_xr",
            Kernel::CgP => "fea_cg_p",
            Kernel::Dot => "fea_dot",
            Kernel::Scalar => "fea_scalar",
            Kernel::Dense => "fea_dense",
            Kernel::Voxel => "fea_voxel",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kernel parses and validates as wgpu's shader compiler takes
    /// it, without a GPU.
    #[test]
    fn every_kernel_compiles() {
        for kernel in Kernel::ALL {
            let source = kernel.source();
            let module = naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{}: {}", kernel.label(), e.emit_to_string(&source)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::default(),
            )
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}: {e:?}", kernel.label()));
            assert_eq!(module.entry_points.len(), 1, "{}", kernel.label());
        }
    }
}
