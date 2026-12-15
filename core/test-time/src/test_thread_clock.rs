// SPDX-License-Identifier: MIT
//! The processor time of the calling thread, for the speed checks of work
//! that runs on the test's own thread (mitcad#4671). The file's name keeps
//! its texts out of the model messages' scan (tools/translations: sources
//! whose names start with `test`).
//!
//! A check's load (other tests, builds and imports beside it) makes the
//! wall time of the same work two or three times as long: the thread waits
//! for a processor. The thread's processor time counts only the time it
//! runs, so those waits do not count. A loaded processor's lower speed
//! still does: with two threads on every core and a lower clock the same
//! work takes more processor time too (about 2.3 times in a fully loaded
//! check, mitcad#4671), so a limit keeps room for a loaded machine. It
//! suits work done on the calling thread
//! alone; work handed to other threads is not counted (such a check keeps
//! the wall time).
//!
//! Read with `clock_gettime(CLOCK_THREAD_CPUTIME_ID)` on Linux, Android,
//! macOS, iOS and FreeBSD and with `GetThreadTimes` on Windows (both in the
//! system libraries the standard library links already, so the crate stays
//! without dependencies); elsewhere there is none and [`ThreadClock`]
//! measures the wall time.

use std::time::{Duration, Instant};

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
    const CLOCK_THREAD_CPUTIME_ID: c_int = 3;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const CLOCK_THREAD_CPUTIME_ID: c_int = 16;
    #[cfg(target_os = "freebsd")]
    const CLOCK_THREAD_CPUTIME_ID: c_int = 14;

    unsafe extern "C" {
        fn clock_gettime(clock: c_int, time: *mut Timespec) -> c_int;
    }

    pub fn thread_cpu_time() -> Option<Duration> {
        let mut time = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `time` is a valid, writable `struct timespec` for the
        // call, and the clock id is the system's own constant.
        let status = unsafe { clock_gettime(CLOCK_THREAD_CPUTIME_ID, &mut time) };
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
        fn GetCurrentThread() -> *mut c_void;
        fn GetThreadTimes(
            thread: *mut c_void,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> c_int;
    }

    pub fn thread_cpu_time() -> Option<Duration> {
        let mut creation = FileTime::default();
        let mut exit = FileTime::default();
        let mut kernel = FileTime::default();
        let mut user = FileTime::default();
        // SAFETY: the pseudo handle of the current thread is always valid,
        // and the four out-parameters are valid, writable `FILETIME`s.
        let ok = unsafe {
            GetThreadTimes(
                GetCurrentThread(),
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

    pub fn thread_cpu_time() -> Option<Duration> {
        None
    }
}

/// The processor time the calling thread has used since it started (user
/// and system time); None on a system without it or when the system does
/// not give it.
pub fn thread_cpu_time() -> Option<Duration> {
    system::thread_cpu_time()
}

/// A clock of the calling thread's processor time and the wall time from
/// its start, for a speed check of work done on that thread.
///
/// ```
/// let clock = mitcad_test_time::ThreadClock::start();
/// let sum: u64 = (0..1000u64).sum();
/// assert_eq!(sum, 499_500);
/// let took = clock.took();
/// mitcad_test_time::assert_within(&format!("the sum ({})", clock.describe()), took,
///     std::time::Duration::from_secs(60));
/// ```
#[derive(Debug, Clone, Copy)]
pub struct ThreadClock {
    cpu: Option<Duration>,
    wall: Instant,
}

impl ThreadClock {
    /// Starts the clock on the calling thread; the readings must be taken
    /// on the same thread.
    pub fn start() -> Self {
        Self {
            cpu: thread_cpu_time(),
            wall: Instant::now(),
        }
    }

    /// The calling thread's processor time since the start; None when the
    /// system gives none.
    pub fn cpu(&self) -> Option<Duration> {
        let start = self.cpu?;
        Some(thread_cpu_time()?.saturating_sub(start))
    }

    /// The wall time since the start.
    pub fn wall(&self) -> Duration {
        self.wall.elapsed()
    }

    /// The time a speed check compares with its limit: the thread's
    /// processor time, else (no such clock) the wall time.
    pub fn took(&self) -> Duration {
        self.cpu().unwrap_or_else(|| self.wall())
    }

    /// Both times for a test's log: "12.3 s of processor time, 30.1 s on
    /// the wall clock", or only the wall time where the system has no
    /// thread clock.
    pub fn describe(&self) -> String {
        let wall = self.wall().as_secs_f64();
        match self.cpu() {
            Some(cpu) => format!(
                "{:.1} s of processor time, {wall:.1} s on the wall clock",
                cpu.as_secs_f64()
            ),
            None => format!("{wall:.1} s on the wall clock (no thread clock on this system)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_supported_systems_give_a_thread_clock() {
        assert!(thread_cpu_time().is_some());
        assert!(ThreadClock::start().cpu().is_some());
    }

    #[test]
    fn busy_work_counts_and_is_no_more_than_the_wall_time() {
        let clock = ThreadClock::start();
        // Spin until the clock moves (Windows counts in scheduler ticks of
        // about 16 ms), at most 20 s of wall time.
        let mut seen = Duration::ZERO;
        while clock.wall() < Duration::from_secs(20) {
            std::hint::black_box(spin(200_000));
            seen = clock.took();
            if seen >= Duration::from_millis(50) {
                break;
            }
        }
        assert!(seen >= Duration::from_millis(50), "{}", clock.describe());
        if let Some(cpu) = clock.cpu() {
            // One thread runs on one processor at a time; the slack covers
            // the clocks' different ticks.
            assert!(
                cpu <= clock.wall() + Duration::from_millis(50),
                "{}",
                clock.describe()
            );
        }
    }

    #[test]
    fn a_sleeping_thread_uses_almost_no_processor_time() {
        let clock = ThreadClock::start();
        std::thread::sleep(Duration::from_millis(300));
        let wall = clock.wall();
        assert!(wall >= Duration::from_millis(300));
        if let Some(cpu) = clock.cpu() {
            assert!(cpu < Duration::from_millis(150), "{}", clock.describe());
            assert!(clock.took() < Duration::from_millis(150));
        } else {
            assert!(clock.took() >= Duration::from_millis(300));
        }
    }

    #[test]
    fn another_threads_work_is_not_counted() {
        let clock = ThreadClock::start();
        let worker = std::thread::spawn(|| {
            let started = Instant::now();
            while started.elapsed() < Duration::from_millis(300) {
                std::hint::black_box(spin(100_000));
            }
        });
        worker.join().expect("the worker ends");
        if let Some(cpu) = clock.cpu() {
            assert!(cpu < Duration::from_millis(150), "{}", clock.describe());
        }
    }

    #[test]
    fn the_description_names_the_times() {
        let text = ThreadClock::start().describe();
        assert!(text.contains("on the wall clock"), "{text}");
        if thread_cpu_time().is_some() {
            assert!(text.contains("of processor time"), "{text}");
        }
    }
}
