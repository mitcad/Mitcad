// SPDX-License-Identifier: MIT
//! The processor time of the whole process, every thread of it together,
//! for the timed steps of `mitcad-cli run --timings` (mitcad#5512). The
//! file's name keeps its texts out of the model messages' scan
//! (tools/translations: sources whose names start with `test`).
//!
//! A step's wall time counts the waits of its threads for a processor
//! while other work loads the machine; the process's processor time does
//! not. Work spread over several threads counts each thread's time, so
//! without load the processor time is at least the wall time of work that
//! keeps a processor busy throughout: the smaller of the two is never less
//! than what the same step takes on a calm machine, and a timing test can
//! hold it to the limit of the wall time (a loaded processor's lower speed
//! still counts, see [`crate::ThreadClock`]).
//!
//! Read with `clock_gettime(CLOCK_PROCESS_CPUTIME_ID)` on Linux, Android,
//! macOS, iOS and FreeBSD and with `GetProcessTimes` on Windows (both in
//! the system libraries the standard library links already, so the crate
//! stays without dependencies); elsewhere there is none.

use std::time::Duration;

#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd"
))]
mod system {
    use std::os::raw::{c_int, c_long};
    use std::time::Duration;

    /// The C library's `struct timespec` (`time_t` is a `long` on these
    /// systems).
    #[repr(C)]
    struct Timespec {
        tv_sec: c_long,
        tv_nsec: c_long,
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    const CLOCK_PROCESS_CPUTIME_ID: c_int = 2;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const CLOCK_PROCESS_CPUTIME_ID: c_int = 12;
    #[cfg(target_os = "freebsd")]
    const CLOCK_PROCESS_CPUTIME_ID: c_int = 15;

    unsafe extern "C" {
        fn clock_gettime(clock: c_int, time: *mut Timespec) -> c_int;
    }

    pub fn process_cpu_time() -> Option<Duration> {
        let mut time = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `time` is a valid, writable `struct timespec` for the
        // call, and the clock id is the system's own constant.
        let status = unsafe { clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &mut time) };
        if status != 0 {
            return None;
        }
        let seconds = u64::try_from(time.tv_sec).ok()?;
        let nanos = u32::try_from(time.tv_nsec)
            .ok()
            .filter(|n| *n < 1_000_000_000)?;
        Some(Duration::new(seconds, nanos))
    }
}

#[cfg(windows)]
mod system {
    use std::os::raw::{c_int, c_void};
    use std::time::Duration;

    /// The system's `FILETIME`: 100 ns intervals in two halves.
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        fn ticks(&self) -> u64 {
            (u64::from(self.high) << 32) | u64::from(self.low)
        }
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn GetProcessTimes(
            process: *mut c_void,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> c_int;
    }

    pub fn process_cpu_time() -> Option<Duration> {
        let mut creation = FileTime::default();
        let mut exit = FileTime::default();
        let mut kernel = FileTime::default();
        let mut user = FileTime::default();
        // SAFETY: the pseudo handle of the current process is always
        // valid, and the four out-parameters are valid, writable
        // `FILETIME`s.
        let ok = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        };
        if ok == 0 {
            return None;
        }
        let ticks = kernel.ticks().checked_add(user.ticks())?;
        Some(Duration::from_nanos(ticks.checked_mul(100)?))
    }
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    windows
)))]
mod system {
    use std::time::Duration;

    pub fn process_cpu_time() -> Option<Duration> {
        None
    }
}

/// The processor time every thread of the process has used since it
/// started (user and system time, the ended threads' too); None on a
/// system without it or when the system does not give it.
pub fn process_cpu_time() -> Option<Duration> {
    system::process_cpu_time()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Busy work the optimiser cannot drop.
    fn spin(rounds: u64) -> u64 {
        let mut x = 0x9e37_79b9_7f4a_7c15_u64;
        for i in 0..rounds {
            x = std::hint::black_box(x.rotate_left(7) ^ i).wrapping_mul(31);
        }
        x
    }

    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    #[test]
    fn the_supported_systems_give_a_process_clock() {
        assert!(process_cpu_time().is_some());
    }

    #[test]
    fn another_threads_work_is_counted() {
        let Some(start) = process_cpu_time() else {
            return;
        };
        // Busy work on a thread that ends before the reading, until the
        // clock has moved (Windows counts in scheduler ticks of about
        // 16 ms), at most 20 s of wall time.
        let worker = std::thread::spawn(|| {
            let started = Instant::now();
            while started.elapsed() < Duration::from_millis(300) {
                std::hint::black_box(spin(100_000));
            }
        });
        worker.join().expect("the worker ends");
        let used = process_cpu_time()
            .expect("the clock read before")
            .saturating_sub(start);
        assert!(
            used >= Duration::from_millis(100),
            "{:.3} s of processor time for 0.3 s of a busy thread",
            used.as_secs_f64()
        );
    }
}
