// SPDX-License-Identifier: MIT
//! The process's memory against the limits it runs under (mitcad#80), for
//! the import's memory guard (`f3d_import.rs`): an allocation that fails
//! ends the process (Rust's allocation failures cannot be caught), so the
//! import gives up its remaining definitions before the memory runs out.

use std::marker::PhantomData;

use mitcad_model::monitor::memory_guard::MemoryReading;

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
        /// Windows (elsewhere 0): the process's committed memory in bytes.
        committed: u64,
        /// Windows: what the process can commit now, before the system's
        /// page files grow (mitcad#7468).
        commit_left: u64,
        /// Windows: the system's commit limit as it is now; 0 when it is
        /// not known.
        commit_limit: u64,
        /// Windows: the commit limit with the page files grown; 0 when
        /// that is not known.
        commit_limit_most: u64,
    }

    unsafe extern "C++" {
        include!("bridge/memory.hpp");
        include!("bridge/trycatch.hpp");

        fn memory_use() -> MemoryUse;

        /// How many allocations inside the geometry kernel have failed so
        /// far, also while a join of faces runs whose own may be taken out
        /// again: for the log only, a guard judges by
        /// [`MemoryUse::failed_allocations`].
        fn failed_allocations_so_far() -> u64;

        /// Gives the memory the C library's allocator holds free back to
        /// the system (glibc's `malloc_trim`; elsewhere nothing).
        fn release_free_memory();

        /// Writes the figures of a refusal of the commands' guard to the
        /// application's log, or to stderr (mitcad#7468).
        fn log_memory_refusal(line: &str);

        /// Whether the commands of this thread open a design (an
        /// `OpeningDesign` lives on it, C++'s or this module's,
        /// mitcad#7468).
        fn opening_design() -> bool;
        fn begin_opening_design();
        fn end_opening_design();
    }
}

pub use ffi::{
    MemoryUse, failed_allocations_so_far, log_memory_refusal, memory_use, opening_design,
    release_free_memory,
};

/// While one lives, the commands this thread gives open a design, as with
/// C++'s `OpeningDesign` (`bridge/memory.hpp`): the headless MCP server's
/// opens. It stays on its thread.
pub struct OpeningDesign(PhantomData<*const ()>);

impl OpeningDesign {
    pub fn begin() -> Self {
        ffi::begin_opening_design();
        Self(PhantomData)
    }
}

impl Drop for OpeningDesign {
    fn drop(&mut self) {
        ffi::end_opening_design();
    }
}

impl MemoryUse {
    /// What a memory guard reads of it.
    pub fn reading(&self) -> MemoryReading {
        MemoryReading {
            share: self.share(),
            held: self.held_share(),
            left: (self.limit > 0).then(|| self.limit.saturating_sub(self.used)),
            left_now: (self.commit_limit > 0).then_some(self.commit_left),
            text: self.describe(),
            failed_allocations: self.failed_allocations,
        }
    }

    /// The figures a refusal is judged by afterwards (mitcad#7468), for the
    /// log: what the process holds, on Windows the system's commit limit now
    /// and grown, and what was measured against which limit.
    pub fn figures(&self) -> String {
        let measured = self.describe();
        if self.commit_limit == 0 {
            return format!("resident={}, measured={measured}", size(self.resident));
        }
        let most = match self.commit_limit_most {
            0 => "unknown".to_owned(),
            most => size(most),
        };
        format!(
            "committed={}, commit_limit={} (left={}), commit_limit_grown={most}, \
             measured={measured}",
            size(self.committed),
            size(self.commit_limit),
            size(self.commit_left),
        )
    }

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

    /// The share of the limit that is memory the process holds, for the
    /// guards' look-ahead at its growth (mitcad#7110): under a limit that
    /// counts reserved address space ([`MemoryUse::refuses_beyond_limit`])
    /// the resident memory against it, else [`MemoryUse::share`].
    pub fn held_share(&self) -> f64 {
        if self.limit > 0 && self.refuses_beyond_limit() {
            self.resident as f64 / self.limit as f64
        } else {
            self.share()
        }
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
