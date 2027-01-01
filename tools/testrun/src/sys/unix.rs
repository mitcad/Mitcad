// SPDX-License-Identifier: MIT
//! Linux and macOS. Linux: each test in a systemd scope of its own
//! (`systemd-run --user --scope`, cgroup v2) where the user's systemd
//! runs: its largest working set while it runs (memory.current less the
//! page cache, sampled; the scope goes when the test ends), its OOM kills,
//! and memory.max as the hard limit. Elsewhere, and
//! for the CPU time everywhere: wait4's rusage of ctest and the children it
//! waited for. macOS additionally samples process-group and descendant
//! RSS through libproc, retaining rusage as a short-process peak fallback.

use std::ffi::CString;
use std::fs::{self, File};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::{Exit, Spec, Usage};

/// A test's ctest, in its own process group (and scope).
pub struct Process {
    // Kept so that its pipes stay; never waited through std (wait4 reaps).
    _child: Child,
    pid: i32,
    unit: Option<String>,
    cgroup: Option<PathBuf>,
    peak: u64,
    /// The working set at the last sample (Linux scopes).
    current: Option<u64>,
    oom: bool,
    rusage: Option<(f64, u64)>,
    /// The scope's CPU time at the last sample (Linux scopes, cpu.stat).
    cgroup_cpu: f64,
    /// How long it waited for a processor at the last sample, seconds
    /// (`sample_wait`), and whether its scope tells that.
    waited: f64,
    scope_waits: bool,
    queue_wait: super::QueueWait,
    wait_sampled: Instant,
    /// The runner's own tests: the file with its made-up wait.
    wait_file: Option<PathBuf>,
    exit: Option<Exit>,
    #[cfg(target_os = "macos")]
    tree: Option<super::macos_process::Tree>,
    #[cfg(target_os = "macos")]
    tree_sampled: bool,
}

/// Starts the test's ctest.
pub fn spawn(spec: &Spec) -> io::Result<Process> {
    let log = File::create(&spec.log)?;
    let errors = log.try_clone()?;
    let name = format!("mitcad-testrun-{}-{}", std::process::id(), spec.seq);
    let unit = spec.cgroup.then_some(name);
    let mut command = match &unit {
        Some(unit) => {
            let mut scoped = Command::new("systemd-run");
            scoped.args(["--user", "--scope", "--quiet", "--collect"]);
            scoped.arg(format!("--unit={unit}"));
            // Beside the runner, in its slice (a job slice's or a check's
            // own, with their memory ceiling), not in the user's default.
            if let Some(slice) = own_slice() {
                scoped.arg(format!("--slice={slice}"));
            }
            if let Some(limit) = spec.limit {
                scoped.arg(format!("--property=MemoryMax={limit}"));
                scoped.arg("--property=MemorySwapMax=0");
            }
            scoped.arg("--").arg(&spec.program);
            scoped
        }
        None => Command::new(&spec.program),
    };
    command
        .args(&spec.args)
        .envs(spec.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(errors)
        .process_group(0);
    // A tagged test may dump core, for its crash's backtrace (mitcad#5742,
    // `crash`): the limit is inherited by systemd-run's exec of the test
    // and by every process of it.
    #[cfg(target_os = "linux")]
    if crate::crash::tag_of(&spec.env).is_some() {
        // SAFETY: the hook runs between fork and exec and makes only the
        // getrlimit and setrlimit system calls.
        unsafe {
            command.pre_exec(|| {
                crate::crash::allow_cores();
                Ok(())
            });
        }
    }
    // `systemd-run --scope` runs the test in its own process, so the
    // test keeps this folder too.
    if let Some(cwd) = &spec.cwd {
        command.current_dir(cwd);
    }
    let child = command.spawn()?;
    let pid = child.id() as i32;
    Ok(Process {
        _child: child,
        pid,
        unit,
        cgroup: None,
        peak: 0,
        current: None,
        oom: false,
        rusage: None,
        cgroup_cpu: 0.0,
        waited: 0.0,
        scope_waits: false,
        queue_wait: super::QueueWait::default(),
        wait_sampled: Instant::now(),
        wait_file: std::env::var_os(super::WAIT_FILES)
            .and_then(|dir| Some(Path::new(&dir).join(spec.log.file_name()?)))
            .filter(|file| file.exists()),
        exit: None,
        #[cfg(target_os = "macos")]
        tree: super::macos_process::Tree::new(pid),
        #[cfg(target_os = "macos")]
        tree_sampled: false,
    })
}

fn seconds(time: libc::timeval) -> f64 {
    time.tv_sec as f64 + time.tv_usec as f64 / 1e6
}

/// ru_maxrss: bytes on macOS, KiB elsewhere.
fn max_rss_bytes(value: libc::c_long) -> u64 {
    let value = value.max(0) as u64;
    if cfg!(target_os = "macos") {
        value
    } else {
        value * 1024
    }
}

fn read_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// How often the waits of a test's threads are read where it has no scope.
const WAIT_SAMPLE: Duration = Duration::from_millis(500);

/// A process and its descendants, itself first (Linux's /proc; elsewhere only
/// itself).
fn tree(pid: i32) -> Vec<i32> {
    let mut all = vec![pid];
    let mut next = 0;
    while next < all.len() {
        for tid in threads(all[next]) {
            let file = format!("/proc/{}/task/{tid}/children", all[next]);
            let children = fs::read_to_string(file).unwrap_or_default();
            let children = children.split_whitespace();
            all.extend(children.filter_map(|pid| pid.parse::<i32>().ok()));
        }
        next += 1;
    }
    all
}

/// A process's threads.
fn threads(pid: i32) -> Vec<i32> {
    let entries = fs::read_dir(format!("/proc/{pid}/task"));
    let names = entries.into_iter().flatten().flatten();
    names
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect()
}

/// Each thread of a process with its whole wait for a processor, seconds.
fn thread_waits(pid: i32) -> Vec<(i32, f64)> {
    threads(pid)
        .into_iter()
        .filter_map(|tid| {
            let text = fs::read_to_string(format!("/proc/{pid}/task/{tid}/schedstat")).ok()?;
            Some((tid, super::run_delay_seconds(&text)?))
        })
        .collect()
}

impl Process {
    /// Linux: the scope's memory while the test runs.
    fn sample_cgroup(&mut self) {
        if !cfg!(target_os = "linux") {
            return;
        }
        let Some(unit) = &self.unit else {
            return;
        };
        if self.cgroup.is_none() {
            let text = fs::read_to_string(format!("/proc/{}/cgroup", self.pid));
            let text = text.unwrap_or_default();
            if let Some(path) = super::scope_path(&text, unit) {
                let relative = path.trim_start_matches('/');
                self.cgroup = Some(Path::new("/sys/fs/cgroup").join(relative));
            }
        }
        let Some(dir) = &self.cgroup else {
            return;
        };
        // The working set (memory.current less the page cache), not
        // memory.peak: the peak counts the cache of every file the test
        // wrote or read (a cargo build's artefacts, a corpus), which the
        // kernel reclaims under the limit, and would inflate the
        // predictions (a fresh cargo test build: 16 GiB peak, mostly cache).
        if let Some(current) = read_u64(&dir.join("memory.current")) {
            let stat = fs::read_to_string(dir.join("memory.stat")).unwrap_or_default();
            let working_set = super::working_set(current, &stat);
            self.peak = self.peak.max(working_set);
            self.current = Some(working_set);
        }
        // The CPU of the whole scope, also of processes never waited for
        // (a test ended at its timeout leaves its children unreaped:
        // wait4's rusage then counts only ctest's own; mitcad#4837).
        let cpu_stat = fs::read_to_string(dir.join("cpu.stat")).unwrap_or_default();
        if let Some(cpu) = super::cgroup_cpu_seconds(&cpu_stat) {
            self.cgroup_cpu = self.cgroup_cpu.max(cpu);
        }
        let events = fs::read_to_string(dir.join("memory.events"));
        let events = events.unwrap_or_default();
        if super::oom_kills(&events) > 0 {
            self.oom = true;
        }
    }

    /// Linux: how long the test has waited for a processor: its scope's
    /// cpu.pressure, else (no scope, or a kernel without pressure information)
    /// its threads' waits, sampled every `WAIT_SAMPLE`.
    fn sample_wait(&mut self) {
        if !cfg!(target_os = "linux") {
            return;
        }
        let told = |file: &Path| {
            let text = fs::read_to_string(file).ok()?;
            super::pressure_seconds(&text)
        };
        if let Some(file) = &self.wait_file {
            self.waited = told(file).unwrap_or(self.waited);
            return;
        }
        if let Some(waited) = self
            .cgroup
            .as_ref()
            .and_then(|dir| told(&dir.join("cpu.pressure")))
        {
            self.scope_waits = true;
            self.waited = self.waited.max(waited);
        }
        let passed = self.wait_sampled.elapsed();
        if self.scope_waits || passed < WAIT_SAMPLE {
            return;
        }
        self.wait_sampled = Instant::now();
        let delays = tree(self.pid).into_iter().flat_map(thread_waits).collect();
        self.waited = self.queue_wait.sample(delays, passed.as_secs_f64());
    }

    /// How long it had waited for a processor at the last poll, seconds; 0
    /// where that is not known (macOS).
    pub fn waited(&self) -> f64 {
        self.waited
    }

    /// The exit once ctest has ended; never blocks.
    pub fn poll(&mut self) -> Option<Exit> {
        if self.exit.is_some() {
            return self.exit;
        }
        self.sample_cgroup();
        self.sample_wait();
        #[cfg(target_os = "macos")]
        {
            if self.tree.is_none() {
                self.tree = super::macos_process::Tree::new(self.pid);
            }
            self.current = self.tree.as_mut().and_then(|tree| tree.sample());
            if let Some(current) = self.current {
                self.peak = self.peak.max(current);
                self.tree_sampled = true;
            }
        }
        let mut status: libc::c_int = 0;
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        let waited = unsafe { libc::wait4(self.pid, &mut status, libc::WNOHANG, &mut usage) };
        if waited == self.pid {
            let cpu = seconds(usage.ru_utime) + seconds(usage.ru_stime);
            self.rusage = Some((cpu, max_rss_bytes(usage.ru_maxrss)));
            self.exit = Some(super::decode_wait_status(status));
        } else if waited < 0 {
            self.exit = Some(Exit {
                success: false,
                code: None,
            });
        }
        self.exit
    }

    /// The test's current memory at the last poll: a Linux scope's working
    /// set or macOS sampled tree RSS; None on an unavailable reading.
    pub fn current(&self) -> Option<u64> {
        self.current
    }

    /// Kills the process group (and the scope).
    pub fn kill(&mut self) {
        if self.exit.is_some() {
            return;
        }
        // Without a scope also what left the process group, as ctest does at
        // its own time limit.
        let left = match self.unit {
            Some(_) => Vec::new(),
            None => tree(self.pid),
        };
        unsafe {
            libc::kill(-self.pid, libc::SIGKILL);
            for pid in left {
                libc::kill(pid, libc::SIGKILL);
            }
        }
        if let Some(unit) = &self.unit {
            let _ = Command::new("systemctl")
                .args(["--user", "kill", "--signal=SIGKILL"])
                .arg(format!("{unit}.scope"))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }

    /// Asks the process group to end (SIGTERM), as `timeout` does, so that a
    /// test's script can clean up; `kill` ends what stays.
    pub fn terminate(&mut self) {
        if self.exit.is_some() {
            return;
        }
        // SAFETY: only signals to the group that `spawn` made.
        unsafe {
            libc::kill(-self.pid, libc::SIGTERM);
            // A stopped process takes the signal only when it goes on.
            libc::kill(-self.pid, libc::SIGCONT);
        }
    }

    /// What the test used (after the exit).
    pub fn usage(&mut self) -> Usage {
        let (rusage_cpu, rss) = self.rusage.unwrap_or((0.0, 0));
        // The larger of the two: the scope's counts the children a timeout
        // left unreaped; rusage covers a test without a scope.
        let cpu = rusage_cpu.max(self.cgroup_cpu);
        Usage {
            cpu,
            peak: self.peak.max(rss),
            over_memory: self.oom,
            tree: self.tree_measured(),
            waited: self.waited,
            late: false,
        }
    }

    fn tree_measured(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.tree_sampled
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.cgroup.is_some()
        }
    }
}

/// The system's CPU load between samples.
pub struct CpuSampler {
    last: Option<(u64, u64)>,
}

#[cfg(target_os = "linux")]
fn system_times() -> Option<(u64, u64)> {
    let text = fs::read_to_string("/proc/stat").ok()?;
    super::parse_cpu_line(text.lines().next()?)
}

#[cfg(target_os = "macos")]
fn system_times() -> Option<(u64, u64)> {
    use std::sync::OnceLock;
    unsafe extern "C" {
        fn mach_host_self() -> u32;
        fn host_statistics(host: u32, flavor: i32, info: *mut i32, count: *mut u32) -> i32;
    }
    // HOST_CPU_LOAD_INFO: user, system, idle and nice ticks.
    const HOST_CPU_LOAD_INFO: i32 = 3;
    static HOST: OnceLock<u32> = OnceLock::new();
    let host = *HOST.get_or_init(|| unsafe { mach_host_self() });
    let mut ticks = [0i32; 4];
    let mut count = 4u32;
    let info = ticks.as_mut_ptr();
    let result = unsafe { host_statistics(host, HOST_CPU_LOAD_INFO, info, &mut count) };
    if result != 0 {
        return None;
    }
    let [user, system, idle, nice] = ticks.map(|t| u64::from(t as u32));
    let total = user + system + idle + nice;
    Some((total - idle, total))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn system_times() -> Option<(u64, u64)> {
    None
}

impl CpuSampler {
    pub fn start() -> CpuSampler {
        CpuSampler {
            last: system_times(),
        }
    }

    /// The load since the last sample, 0 to 1.
    pub fn sample(&mut self) -> Option<f64> {
        let now = system_times()?;
        let before = self.last.replace(now)?;
        Some(super::load_between(before, now))
    }
}

/// This process's cgroup v2 path (`/user.slice/...`).
fn own_cgroup() -> Option<String> {
    let text = fs::read_to_string("/proc/self/cgroup").ok()?;
    super::cgroup_path(&text).map(str::to_owned)
}

/// The slice of the user's systemd this process runs in (Linux), where
/// the tests' scopes go: they then stay under that slice's memory ceiling
/// (a job slice's, or a check's own slice), which a scope in the user's
/// default slice would leave.
pub fn own_slice() -> Option<&'static str> {
    use std::sync::OnceLock;
    static SLICE: OnceLock<Option<String>> = OnceLock::new();
    let slice = SLICE.get_or_init(|| {
        let path = own_cgroup()?;
        super::user_slice(&path).map(str::to_owned)
    });
    slice.as_deref()
}

/// The memory limits on this process's cgroup and every cgroup above it
/// (the lower of memory.max and memory.high), bytes: each as (its level, 0
/// for the process's own cgroup, the limit, the cgroup's working set:
/// memory.current less its page cache).
#[cfg(not(target_os = "macos"))]
fn cgroup_limits() -> Vec<(usize, u64, u64)> {
    let Some(path) = own_cgroup() else {
        return Vec::new();
    };
    let read = |dir: &Path, file: &str| fs::read_to_string(dir.join(file)).unwrap_or_default();
    let mut limits = Vec::new();
    for (index, level) in super::cgroup_levels(&path).into_iter().enumerate() {
        let dir = Path::new("/sys/fs/cgroup").join(level.trim_start_matches('/'));
        let max = read(&dir, "memory.max");
        let Some(limit) = super::cgroup_limit(&max, &read(&dir, "memory.high")) else {
            continue;
        };
        let current = read_u64(&dir.join("memory.current")).unwrap_or(0);
        let used = super::working_set(current, &read(&dir, "memory.stat"));
        limits.push((index, limit, used));
    }
    limits
}

/// The machine's physical memory, bytes; on Linux the lowest memory limit
/// of the cgroups this process runs in where lower (its own scope's, a
/// check's or a job slice's), so that the budget is a share of what the
/// run may use rather than of the whole machine.
#[cfg(not(target_os = "macos"))]
pub fn physical_memory() -> Option<u64> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let total = super::meminfo_bytes(&text, "MemTotal")?;
    let lowest = cgroup_limits().into_iter().map(|(_, limit, _)| limit).min();
    Some(lowest.map_or(total, |limit| limit.min(total)))
}

#[cfg(target_os = "macos")]
pub fn physical_memory() -> Option<u64> {
    let mut value: u64 = 0;
    let mut size = size_of::<u64>();
    let name = c"hw.memsize";
    let out = std::ptr::from_mut(&mut value).cast::<libc::c_void>();
    let null = std::ptr::null_mut();
    let result = unsafe { libc::sysctlbyname(name.as_ptr(), out, &mut size, null, 0) };
    (result == 0).then_some(value)
}

/// Windows' commit limit has no counterpart that would raise the budget
/// here: the physical memory (on Linux the lowest cgroup limit the run is
/// under) is the basis.
pub fn commit_limit() -> Option<u64> {
    None
}

/// The physical memory available now, bytes (Linux): the machine's, or
/// less where a cgroup above this process is nearer its limit (the tests'
/// scopes are in its slice, beside its own scope, so the other jobs of a
/// shared job slice count too; its own scope's limit is the budget's).
#[cfg(not(target_os = "macos"))]
pub fn available_memory() -> Option<u64> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let machine = super::meminfo_bytes(&text, "MemAvailable")?;
    #[cfg(not(target_os = "macos"))]
    let machine = cgroup_limits()
        .into_iter()
        .filter(|level| level.0 > 0)
        .map(|(_, limit, used)| limit.saturating_sub(used))
        .fold(machine, u64::min);
    Some(machine)
}

/// Native VM statistics and memory pressure, rather than Linux's procfs.
#[cfg(target_os = "macos")]
pub fn available_memory() -> Option<u64> {
    Some(super::macos::available_memory())
}

/// The free disk space of the file system the path is on, bytes.
#[allow(clippy::unnecessary_cast, clippy::useless_conversion)]
pub fn disk_free(path: &Path) -> Option<u64> {
    let name = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(name.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    Some(stat.f_bavail as u64 * stat.f_frsize as u64)
}

/// Whether tests can run in systemd scopes of their own (Linux with the
/// user's systemd and cgroup v2).
pub fn cgroups_available() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    Command::new("systemd-run")
        .args(["--user", "--scope", "--quiet", "true"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// How tests are measured here.
pub fn method(cgroup: bool) -> &'static str {
    if cgroup {
        "a systemd scope per test (cgroup working set, memory.max, rusage CPU time)"
    } else if cfg!(target_os = "macos") {
        "libproc sampled process-tree RSS (shared pages may count twice; short-lived children may be missed; no hard limit), rusage CPU and largest-process peak fallback"
    } else {
        "rusage of ctest's children (CPU time; the peak of the largest process)"
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::io::Write;
    use std::thread;

    use super::*;

    /// W-757: the wait comes from the system's own files, a scope's
    /// cpu.pressure and without a scope the threads' schedstat.
    #[test]
    fn the_wait_beside_a_load_is_read_from_the_systems_files() {
        // Two loops on one processor: one waits while the other runs.
        let script = "cpu=$(cut -d' ' -f39 /proc/self/stat); for i in 1 2; do \
                      taskset -c $cpu timeout 30 sh -c 'while :; do :; done' & done; wait";
        for cgroup in [false, true] {
            if cgroup && !cgroups_available() {
                // Past the test harness, which keeps the output of a pass.
                let _ = writeln!(
                    io::stderr(),
                    "no systemd scopes here: cpu.pressure not read"
                );
                continue;
            }
            let log = std::env::temp_dir().join(format!(
                "mitcad-testrun-wait-{cgroup}-{}.log",
                std::process::id()
            ));
            let spec = Spec {
                program: "sh".to_owned(),
                args: vec!["-c".to_owned(), script.to_owned()],
                log: log.clone(),
                limit: None,
                seq: 757,
                cgroup,
                env: Vec::new(),
                cwd: None,
            };
            let mut process = spawn(&spec).unwrap();
            let deadline = Instant::now() + Duration::from_secs(20);
            // In a scope what it waits from the time the scope is known:
            // until then its threads' waits count.
            let mut before = None;
            let grown = loop {
                let ended = process.poll();
                let said = fs::read_to_string(&log).unwrap_or_default();
                assert_eq!(ended, None, "scope {cgroup}: {said}");
                if !cgroup || process.cgroup.is_some() {
                    let grown = process.waited() - *before.get_or_insert(process.waited());
                    if grown >= 0.1 || Instant::now() >= deadline {
                        break grown;
                    }
                }
                assert!(Instant::now() < deadline, "no scope: {said}");
                thread::sleep(Duration::from_millis(20));
            };
            let from_scope = process.scope_waits;
            process.kill();
            while process.poll().is_none() {
                thread::sleep(Duration::from_millis(20));
            }
            let _ = fs::remove_file(&log);
            assert!(grown >= 0.1, "scope {cgroup}: waited {grown} s in 20 s");
            // A kernel without pressure information has no such file.
            let pressure = Path::new("/proc/pressure/cpu").exists();
            assert_eq!(from_scope, cgroup && pressure);
            if cgroup && !pressure {
                let _ = writeln!(
                    io::stderr(),
                    "no pressure information here: cpu.pressure not read"
                );
            }
        }
    }
}
