// SPDX-License-Identifier: MIT
//! The process's memory against the limits it runs under (mitcad#80), for
//! the import's memory guard (`f3d_import.rs`): an allocation that fails
//! ends the process (Rust's allocation failures cannot be caught), so the
//! import gives up its remaining definitions before the memory runs out.

#[cxx::bridge(namespace = "mitcad::bridge")]
pub mod ffi {
    /// The process's memory against the tightest of its limits.
    #[derive(Debug, Clone)]
    struct MemoryUse {
        /// Bytes in use as the limit counts them (address space, data,
        /// committed or resident memory).
        used: u64,
        /// The limit in bytes; 0 when none is known.
        limit: u64,
        /// The resident memory in bytes.
        resident: u64,
        /// What the limit is ("address-space limit", ...); empty without
        /// one.
        limit_kind: String,
        /// How many allocations inside the geometry kernel have failed in
        /// the process so far (mitcad#132), also those it caught inside.
        failed_allocations: u64,
    }

    unsafe extern "C++" {
        include!("bridge/memory.hpp");
        include!("bridge/trycatch.hpp");

        fn memory_use() -> MemoryUse;

        /// Gives the memory the C library's allocator holds free back to
        /// the system (glibc's `malloc_trim`; elsewhere nothing).
        fn release_free_memory();
    }
}

pub use ffi::{MemoryUse, memory_use, release_free_memory};

impl MemoryUse {
    /// The share of the limit in use (0 without a limit).
    pub fn share(&self) -> f64 {
        if self.limit == 0 {
            0.0
        } else {
            self.used as f64 / self.limit as f64
        }
    }

    /// The memory in use against a limit given in bytes, when that is the
    /// tighter one: the resident memory against it.
    pub fn within(mut self, limit: Option<u64>) -> Self {
        if let Some(limit) = limit.filter(|l| *l > 0)
            && (self.limit == 0 || self.resident as f64 / limit as f64 > self.share())
        {
            self.used = self.resident;
            self.limit = limit;
            self.limit_kind = "the import's memory limit".to_owned();
        }
        self
    }

    /// The resident memory against the memory the system has left without
    /// its swap, when that is the tighter one (Linux; elsewhere as it is).
    /// The process's limits count swap as memory left (`memory_use`), so an
    /// import that grows past the system's memory can go on into swap
    /// before its guard gives anything up, and the system stops responding
    /// meanwhile (mitcad#5892: a large package's import on a desktop with
    /// 16 GB of swap, until the system's out-of-memory killer ended it).
    /// The `.f3d` import's memory guard measures with it.
    pub fn within_physical_memory(mut self) -> Self {
        if let Some(available) = available_physical_memory() {
            let limit = self.resident.saturating_add(available);
            if limit > 0 && self.resident as f64 / limit as f64 > self.share() {
                self.used = self.resident;
                self.limit = limit;
                self.limit_kind = "the memory the system has left without swap".to_owned();
            }
        }
        self
    }

    /// Whether the tightest limit refuses memory rather than ending the
    /// process beyond it (`ulimit -v`, `ulimit -d`): it counts reserved
    /// address space too (thread stacks, the allocator's arenas), and a
    /// reservation beyond it fails, which the import's thread start
    /// answers with a smaller stack (mitcad#58).
    pub fn refuses_beyond_limit(&self) -> bool {
        self.limit_kind == "address-space limit" || self.limit_kind == "data limit"
    }

    /// E.g. "9.8 GiB of 11.4 GiB (address-space limit)".
    pub fn describe(&self) -> String {
        if self.limit == 0 {
            format!("{} resident", size(self.resident))
        } else {
            format!(
                "{} of {} ({})",
                size(self.used),
                size(self.limit),
                self.limit_kind
            )
        }
    }
}

/// The memory the system can still give without swapping, in bytes
/// (`MemAvailable` of `/proc/meminfo`); None where it is not known.
#[cfg(target_os = "linux")]
fn available_physical_memory() -> Option<u64> {
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    mitcad_import::memory_guard::available_from_meminfo(&meminfo)
}

#[cfg(not(target_os = "linux"))]
fn available_physical_memory() -> Option<u64> {
    None
}

/// A size in MiB, or in GiB from 1 GiB on.
fn size(bytes: u64) -> String {
    let mib = bytes as f64 / f64::from(1u32 << 20);
    if mib < 1024.0 {
        format!("{mib:.0} MiB")
    } else {
        format!("{:.1} GiB", mib / 1024.0)
    }
}
