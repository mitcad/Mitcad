// SPDX-License-Identifier: MIT
//! The computer's memory as the solvers' limits need it (mitcad#6762): how
//! much of it is available now, read from the system on Linux, Windows and
//! macOS. The airflow solver may use all of it, a finite element study half
//! (`mitcad-model`'s `solver_memory`).

/// The computer's physical memory, bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory {
    /// What programs can still take without swapping.
    pub available: u64,
    /// All of it.
    pub physical: u64,
}

/// The computer's memory now; none where the system does not say.
pub fn read() -> Option<Memory> {
    system::read()
}

/// `MemAvailable` and `MemTotal` of a Linux `/proc/meminfo` text.
#[cfg(any(target_os = "linux", test))]
fn from_meminfo(text: &str) -> Option<Memory> {
    let bytes = |name: &str| -> Option<u64> {
        let line = text.lines().find(|l| l.starts_with(name))?;
        let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kib.saturating_mul(1024))
    };
    Some(Memory {
        available: bytes("MemAvailable:")?,
        physical: bytes("MemTotal:")?,
    })
}

/// The bytes macOS can give: its free and inactive pages under normal memory
/// pressure, only the free ones under a warning or when the pressure is not
/// known, none when it is critical.
#[cfg(any(target_os = "macos", test))]
fn from_pages(free: u64, inactive: u64, page_size: u64, pressure: Option<u32>) -> u64 {
    let pages = match pressure {
        Some(1) => free.saturating_add(inactive),
        Some(level) if level & 4 != 0 => 0,
        _ => free,
    };
    pages.saturating_mul(page_size)
}

#[cfg(target_os = "linux")]
mod system {
    use super::Memory;

    pub fn read() -> Option<Memory> {
        super::from_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }
}

#[cfg(windows)]
mod system {
    use super::Memory;

    /// The system's `MEMORYSTATUSEX`.
    #[repr(C)]
    #[derive(Default)]
    #[allow(dead_code)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
    }

    pub fn read() -> Option<Memory> {
        let mut status = MemoryStatusEx {
            length: size_of::<MemoryStatusEx>() as u32,
            ..MemoryStatusEx::default()
        };
        // SAFETY: `status` is a valid, writable `MEMORYSTATUSEX` whose
        // length is set, as the call asks.
        let ok = unsafe { GlobalMemoryStatusEx(&mut status) } != 0;
        ok.then_some(Memory {
            // Not more than the system can still commit: an allocation
            // beyond that fails, also with physical memory available.
            available: status.avail_phys.min(status.avail_page_file),
            physical: status.total_phys,
        })
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::CStr;
    use std::sync::OnceLock;

    use super::Memory;

    /// A number the system keeps under `name`; `T` is the number's type.
    fn number<T: Copy + Default>(name: &CStr) -> Option<T> {
        let mut value = T::default();
        let mut size = size_of::<T>();
        // SAFETY: `value` is writable for the `size` bytes given, and the
        // call writes no more than that.
        let result = unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                std::ptr::from_mut(&mut value).cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        (result == 0 && size == size_of::<T>()).then_some(value)
    }

    pub fn read() -> Option<Memory> {
        unsafe extern "C" {
            fn mach_host_self() -> libc::mach_port_t;
        }
        // Each call takes another reference to the port: asked once.
        static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
        // SAFETY: the call takes nothing and gives the host's port.
        let host = *HOST.get_or_init(|| unsafe { mach_host_self() });
        // SAFETY: the call only reads a constant of the system.
        let page_size = u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).ok()?;
        // SAFETY: the structure holds integers only; zeros are valid.
        let mut stats: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
        let mut count = libc::HOST_VM_INFO64_COUNT;
        // SAFETY: `stats` is writable and `count` is its size in the units
        // the call counts in.
        let result = unsafe {
            libc::host_statistics64(
                host,
                libc::HOST_VM_INFO64,
                std::ptr::from_mut(&mut stats).cast(),
                &mut count,
            )
        };
        // The inactive pages are the third number.
        if result != libc::KERN_SUCCESS || count < 3 {
            return None;
        }
        Some(Memory {
            available: super::from_pages(
                u64::from(stats.free_count),
                u64::from(stats.inactive_count),
                page_size,
                number::<u32>(c"kern.memorystatus_vm_pressure_level"),
            ),
            physical: number::<u64>(c"hw.memsize")?,
        })
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod system {
    pub fn read() -> Option<super::Memory> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The systems MitCad runs on say what is available, and it is no more
    /// than the computer has. (A Mac under memory pressure may have none.)
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    #[test]
    fn the_available_memory_fits_the_physical_memory() {
        let memory = read().expect("the system says");
        assert!(memory.physical > 0);
        assert!(memory.available <= memory.physical, "{memory:?}");
        #[cfg(not(target_os = "macos"))]
        assert!(memory.available > 0, "{memory:?}");
    }

    #[test]
    fn meminfo_gives_the_available_and_the_whole_memory() {
        let text = "MemTotal:       31457280 kB\nMemFree:          524288 kB\n\
                    MemAvailable:    2097152 kB\nSwapFree:       16777216 kB\n";
        let expected = Memory {
            available: 2 << 30,
            physical: 30 << 30,
        };
        assert_eq!(from_meminfo(text), Some(expected));
        assert_eq!(from_meminfo("MemTotal: 1 kB\n"), None);
        assert_eq!(
            from_meminfo("MemTotal: 1 kB\nMemAvailable: many kB\n"),
            None
        );
    }

    #[test]
    fn memory_pressure_leaves_fewer_pages() {
        assert_eq!(from_pages(100, 200, 16384, Some(1)), 300 * 16384);
        assert_eq!(from_pages(100, 200, 16384, Some(2)), 100 * 16384);
        assert_eq!(from_pages(100, 200, 16384, Some(4)), 0);
        assert_eq!(from_pages(100, 200, 4096, None), 100 * 4096);
        assert_eq!(from_pages(u64::MAX, 1, 16384, Some(1)), u64::MAX);
    }
}
