// SPDX-License-Identifier: MIT
//! The rules of the GPU comparisons (mitcad#1335 section 15, criterion 4;
//! mitcad#3882, mitcad#5694): whether a comparison runs, is skipped or
//! fails on the adapters a machine has, and the record of each comparison
//! that ran. No GPU is needed for these rules; the comparisons themselves
//! are core.fea's `gpu_backend` tests and core.tetmesh's
//! `gpu_backend_matches_the_cpu_on_the_phase_1_cases`, run on a real
//! adapter by the ctest `core.fea_gpu` (`core/fea/gpu-check.cmake`).
//!
//! - **The requirement** ([`GpuRequirement`], `MITCAD_FEA_REQUIRE_GPU`):
//!   unset or empty, a machine without an adapter skips the comparisons
//!   and says so; `hardware`, they must run on a hardware GPU (a discrete
//!   or integrated adapter): an adapter emulated on the CPU (Mesa's
//!   lavapipe, Windows' WARP) or a virtual one fails them, because
//!   criterion 4 is about real adapters; any other value, they must run on
//!   some adapter, a software one counting (a check of the GPU code, not
//!   criterion 4 on a real adapter); `0`, they are skipped on purpose,
//!   which the skip says.
//! - **A GPU the backend cannot use** fails the comparisons whatever the
//!   requirement, also when a software adapter could take its place: a
//!   hardware adapter whose device is refused or whose kernels do not
//!   compile is a fault to see, not a reason to compare on the emulation.
//! - **The difference** ([`relative_difference`]): the largest deviation of
//!   any node over the largest displacement of the CPU's solution. A value
//!   that is not finite, a missing one or a solution that does not move
//!   makes it a NaN, which is not within [`LIMIT`]: a GPU that answers
//!   NaNs never counts as one that agrees.
//! - **The record** (`MITCAD_FEA_GPU_RECORD`, a file `core.fea_gpu` names
//!   and starts with [`RECORD_HEADER`]): each comparison appends a row of
//!   a Markdown table, before its result is asserted, so that a failing
//!   comparison's value is kept too: the comparison, the adapter with its
//!   graphics interface as the solutions name it, the adapter's type, the
//!   system's size, the largest relative difference and whether it is
//!   within [`LIMIT`].

use std::io::Write;
use std::path::Path;

/// The largest relative difference between the CPU's and the GPU's
/// displacements criterion 4 allows (mitcad#1335 section 15).
pub const LIMIT: f64 = 1e-6;

/// The variable that sets the requirement.
pub const REQUIRE_VARIABLE: &str = "MITCAD_FEA_REQUIRE_GPU";

/// The variable naming the record file.
pub const RECORD_VARIABLE: &str = "MITCAD_FEA_GPU_RECORD";

/// The record's table header (two lines), which `core.fea_gpu` writes
/// before the comparisons append their rows.
pub const RECORD_HEADER: &str = "| comparison | adapter | adapter type | size | largest relative difference | within 1e-6 |\n|---|---|---|---|---|---|\n";

/// What a machine must have for the GPU comparisons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuRequirement {
    /// Unset or empty: compared where an adapter is, skipped elsewhere.
    Optional,
    /// `0`: skipped on purpose.
    Off,
    /// Any adapter, a software one counting.
    Any,
    /// A hardware GPU (discrete or integrated).
    Hardware,
}

impl GpuRequirement {
    /// The requirement a value of `MITCAD_FEA_REQUIRE_GPU` sets.
    pub fn parse(value: Option<&str>) -> GpuRequirement {
        match value.map(str::trim) {
            None | Some("") => GpuRequirement::Optional,
            Some("0") => GpuRequirement::Off,
            Some(value) if value.eq_ignore_ascii_case("hardware") => GpuRequirement::Hardware,
            Some(_) => GpuRequirement::Any,
        }
    }

    /// The requirement of this process's environment.
    pub fn from_env() -> GpuRequirement {
        let value = std::env::var_os(REQUIRE_VARIABLE);
        GpuRequirement::parse(value.as_ref().map(|v| v.to_string_lossy()).as_deref())
    }
}

/// The adapters the backend found ([`crate::compute::gpu_device`] and
/// [`crate::compute::gpu_failure`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Adapters {
    /// The hardware GPU the backend opened (`gpu_device(false)`).
    pub hardware: Option<String>,
    /// The adapter it computes on when asked for any GPU
    /// (`gpu_device(true)`): the hardware one, or a software one.
    pub any: Option<String>,
    /// Why an adapter that was there could not be used.
    pub failure: Option<String>,
}

impl Adapters {
    /// The adapters of this machine, as the backend finds them.
    pub fn found() -> Adapters {
        let hardware = crate::compute::gpu_device(false);
        let any = crate::compute::gpu_device(true);
        Adapters {
            hardware,
            any,
            failure: crate::compute::gpu_failure(),
        }
    }
}

/// Whether the comparisons run, and on which adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Compare on this adapter (its name as the solutions give it).
    Run(String),
    /// Skipped, with the reason to print.
    Skip(String),
}

/// The decision for `requirement` on `adapters`; an error is a failure of
/// the comparison, with its reason.
pub fn decide(requirement: GpuRequirement, adapters: &Adapters) -> Result<Decision, String> {
    if requirement == GpuRequirement::Off {
        return Ok(Decision::Skip(format!(
            "{REQUIRE_VARIABLE}=0: the GPU comparison is skipped on purpose"
        )));
    }
    if let Some(why) = &adapters.failure {
        return Err(format!(
            "a GPU is there but the backend cannot use it: {why}"
        ));
    }
    if let Some(name) = &adapters.hardware {
        return Ok(Decision::Run(name.clone()));
    }
    match (&adapters.any, requirement) {
        (Some(name), GpuRequirement::Hardware) => Err(format!(
            "{REQUIRE_VARIABLE}=hardware and the only adapter is {name}: an adapter emulated \
             on the CPU or a virtual one is not a hardware GPU, so criterion 4 is not shown on it"
        )),
        (Some(name), _) => Ok(Decision::Run(name.clone())),
        (None, GpuRequirement::Optional) => Ok(Decision::Skip(
            "no GPU adapter on this machine: the GPU comparison is not run".to_owned(),
        )),
        (None, _) => Err(format!(
            "{REQUIRE_VARIABLE} is set and this machine has no GPU adapter"
        )),
    }
}

/// The type of the adapter `device` (as the solutions name it) in the
/// record, `hardware` being the hardware GPU the backend found.
pub fn adapter_type(device: &str, hardware: Option<&str>) -> &'static str {
    if device == "CPU" {
        "the CPU (no GPU)"
    } else if Some(device) == hardware {
        "hardware GPU"
    } else if device.ends_with(", emulated on the CPU)") {
        "software, emulated on the CPU"
    } else {
        "virtual or other adapter"
    }
}

/// The largest difference between two fields (a displacement's three
/// components a node, or one value an unknown) over the largest magnitude
/// of `reference`, the CPU's. NaN when they cannot be compared: a value of
/// either is not finite (`f64::max` would pass over a NaN and find no
/// difference), their lengths differ, or `reference` is zero everywhere.
pub fn relative_difference<const N: usize>(reference: &[[f64; N]], other: &[[f64; N]]) -> f64 {
    let finite = |field: &[[f64; N]]| field.iter().flatten().all(|v| v.is_finite());
    if reference.len() != other.len() || !finite(reference) || !finite(other) {
        return f64::NAN;
    }
    let norm = |v: [f64; N]| v.iter().map(|c| c * c).sum::<f64>().sqrt();
    let largest = reference.iter().map(|u| norm(*u)).fold(0.0, f64::max);
    let difference = reference
        .iter()
        .zip(other)
        .map(|(u, v)| norm(std::array::from_fn(|k| u[k] - v[k])))
        .fold(0.0, f64::max);
    if largest > 0.0 {
        difference / largest
    } else {
        f64::NAN
    }
}

/// One comparison of the CPU's and the GPU's solutions.
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison<'a> {
    /// The comparison, such as `cantilever` or `nafems-le1 step 0`.
    pub name: &'a str,
    /// The GPU's adapter as the solution names it.
    pub device: &'a str,
    /// The adapter's type ([`adapter_type`]).
    pub adapter_type: &'a str,
    /// The system's size, such as `1 875 unknowns`.
    pub size: String,
    /// The largest relative difference of the displacements.
    pub difference: f64,
}

impl Comparison<'_> {
    /// Whether the difference is within [`LIMIT`] (a NaN is not).
    pub fn within(&self) -> bool {
        self.difference <= LIMIT
    }

    /// The comparison's row of the record (with its line end).
    pub fn row(&self) -> String {
        let cell = |text: &str| text.replace('|', "/");
        format!(
            "| {} | {} | {} | {} | {:.2e} | {} |\n",
            cell(self.name),
            cell(self.device),
            self.adapter_type,
            cell(&self.size),
            self.difference,
            if self.within() { "yes" } else { "NO" }
        )
    }
}

/// Appends `comparison`'s row to the record file `path`.
pub fn append_row(path: &Path, comparison: &Comparison) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    file.write_all(comparison.row().as_bytes())
}

/// Appends `comparison`'s row to the record `MITCAD_FEA_GPU_RECORD` names;
/// nothing when it is unset.
pub fn record(comparison: &Comparison) -> std::io::Result<()> {
    match std::env::var_os(RECORD_VARIABLE) {
        Some(path) if !path.is_empty() => append_row(Path::new(&path), comparison),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapters(hardware: Option<&str>, any: Option<&str>, failure: Option<&str>) -> Adapters {
        Adapters {
            hardware: hardware.map(str::to_owned),
            any: any.map(str::to_owned),
            failure: failure.map(str::to_owned),
        }
    }

    const NVIDIA: &str = "NVIDIA GeForce RTX 3060 (Vulkan)";
    const LAVAPIPE: &str = "llvmpipe (LLVM 19.1.1, 256 bits) (Vulkan, emulated on the CPU)";

    #[test]
    fn the_variable_sets_the_requirement() {
        use GpuRequirement::*;
        assert_eq!(GpuRequirement::parse(None), Optional);
        assert_eq!(GpuRequirement::parse(Some("")), Optional);
        assert_eq!(GpuRequirement::parse(Some(" ")), Optional);
        assert_eq!(GpuRequirement::parse(Some("0")), Off);
        assert_eq!(GpuRequirement::parse(Some("1")), Any);
        assert_eq!(GpuRequirement::parse(Some("yes")), Any);
        assert_eq!(GpuRequirement::parse(Some("hardware")), Hardware);
        assert_eq!(GpuRequirement::parse(Some("Hardware\n")), Hardware);
    }

    #[test]
    fn a_hardware_gpu_runs_the_comparison_whatever_the_requirement() {
        let found = adapters(Some(NVIDIA), Some(NVIDIA), None);
        for requirement in [
            GpuRequirement::Optional,
            GpuRequirement::Any,
            GpuRequirement::Hardware,
        ] {
            assert_eq!(
                decide(requirement, &found),
                Ok(Decision::Run(NVIDIA.to_owned()))
            );
        }
        assert!(matches!(
            decide(GpuRequirement::Off, &found),
            Ok(Decision::Skip(why)) if why.contains("on purpose")
        ));
    }

    #[test]
    fn a_software_adapter_counts_only_when_hardware_is_not_required() {
        let found = adapters(None, Some(LAVAPIPE), None);
        assert_eq!(
            decide(GpuRequirement::Optional, &found),
            Ok(Decision::Run(LAVAPIPE.to_owned()))
        );
        assert_eq!(
            decide(GpuRequirement::Any, &found),
            Ok(Decision::Run(LAVAPIPE.to_owned()))
        );
        let refused = decide(GpuRequirement::Hardware, &found).expect_err("not a hardware GPU");
        assert!(refused.contains("llvmpipe"), "{refused}");
        assert!(refused.contains("not a hardware GPU"), "{refused}");
    }

    #[test]
    fn no_adapter_skips_only_without_the_variable() {
        let found = Adapters::default();
        assert!(matches!(
            decide(GpuRequirement::Optional, &found),
            Ok(Decision::Skip(why)) if why.contains("not run")
        ));
        for requirement in [GpuRequirement::Any, GpuRequirement::Hardware] {
            let failed = decide(requirement, &found).expect_err("required");
            assert!(failed.contains("no GPU adapter"), "{failed}");
        }
    }

    #[test]
    fn a_gpu_the_backend_cannot_use_fails_even_beside_a_software_adapter() {
        let why = "Device creation failed";
        for found in [
            adapters(None, None, Some(why)),
            adapters(None, Some(LAVAPIPE), Some(why)),
        ] {
            for requirement in [
                GpuRequirement::Optional,
                GpuRequirement::Any,
                GpuRequirement::Hardware,
            ] {
                let failed = decide(requirement, &found).expect_err("a fault of the backend");
                assert!(failed.contains("cannot use it"), "{failed}");
                assert!(failed.contains(why), "{failed}");
            }
        }
    }

    #[test]
    fn the_adapter_type_tells_hardware_from_an_emulation() {
        assert_eq!(adapter_type(NVIDIA, Some(NVIDIA)), "hardware GPU");
        assert_eq!(
            adapter_type(LAVAPIPE, None),
            "software, emulated on the CPU"
        );
        assert_eq!(
            adapter_type("Virtio-GPU Venus (Vulkan)", None),
            "virtual or other adapter"
        );
        assert_eq!(adapter_type("CPU", None), "the CPU (no GPU)");
    }

    #[test]
    fn the_difference_is_the_largest_over_the_largest_displacement() {
        let cpu = [[0.0, 0.0, 0.0], [3.0, 4.0, 0.0], [0.0, 0.0, -2.0]];
        assert_eq!(relative_difference(&cpu, &cpu), 0.0);
        let mut gpu = cpu;
        gpu[2] = [0.0, 0.003, -2.004];
        // 0.005 over 5.
        assert!((relative_difference(&cpu, &gpu) - 1e-3).abs() < 1e-12);
        // One value an unknown: 0.5 over 4.
        assert_eq!(
            relative_difference(&[[4.0], [-1.0]], &[[4.0], [-1.5]]),
            0.125
        );
    }

    #[test]
    fn a_solution_that_cannot_be_compared_is_never_within_the_limit() {
        let cpu = [[1.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
        let within = |a: &[[f64; 3]], b: &[[f64; 3]]| relative_difference(a, b) <= LIMIT;
        assert!(within(&cpu, &cpu));
        // The GPU answers a NaN or an infinity at one node, or all of them.
        for bad in [f64::NAN, f64::INFINITY] {
            assert!(!within(&cpu, &[[1.0, 0.0, 0.0], [0.0, bad, 0.0]]));
            assert!(!within(&cpu, &[[bad; 3]; 2]));
        }
        // A node missing, no node at all, and nothing that moves.
        assert!(!within(&cpu, &cpu[..1]));
        assert!(!within(&[], &[]));
        assert!(!within(&[[0.0; 3]; 2], &[[0.0; 3]; 2]));
    }

    #[test]
    fn rows_are_appended_below_the_head() {
        let folder = std::env::temp_dir().join(format!("mitcad-gpu-record-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let path = folder.join("record.md");
        std::fs::write(&path, RECORD_HEADER).expect("the head");
        let mut comparison = Comparison {
            name: "nafems-le1 step 0",
            device: LAVAPIPE,
            adapter_type: "software, emulated on the CPU",
            size: "981 nodes".to_owned(),
            difference: 2.4e-12,
        };
        append_row(&path, &comparison).expect("a row");
        let first = comparison.row();
        comparison.difference = f64::NAN;
        append_row(&path, &comparison).expect("a row");
        let written = std::fs::read_to_string(&path).expect("the record");
        assert_eq!(
            written,
            format!("{RECORD_HEADER}{first}{}", comparison.row())
        );
        std::fs::remove_dir_all(&folder).expect("the folder goes");
    }

    #[test]
    fn a_row_keeps_the_adapter_and_the_difference() {
        let mut comparison = Comparison {
            name: "cantilever",
            device: NVIDIA,
            adapter_type: "hardware GPU",
            size: "1 875 unknowns".to_owned(),
            difference: 1.93e-11,
        };
        assert!(comparison.within());
        assert_eq!(
            comparison.row(),
            "| cantilever | NVIDIA GeForce RTX 3060 (Vulkan) | hardware GPU | 1 875 unknowns | 1.93e-11 | yes |\n"
        );
        comparison.difference = 2e-6;
        assert!(!comparison.within());
        assert!(comparison.row().ends_with("| 2.00e-6 | NO |\n"));
        comparison.difference = f64::NAN;
        assert!(!comparison.within());
        assert!(comparison.row().ends_with("| NaN | NO |\n"));
        // A bar in a name does not break the table.
        comparison.name = "a|b";
        assert!(comparison.row().starts_with("| a/b |"));
        assert_eq!(RECORD_HEADER.lines().count(), 2);
        assert_eq!(
            RECORD_HEADER.lines().next().map(|l| l.matches('|').count()),
            comparison
                .row()
                .lines()
                .next()
                .map(|l| l.matches('|').count())
        );
    }
}
