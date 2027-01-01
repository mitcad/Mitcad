// SPDX-License-Identifier: MIT
//! The command line.

use std::path::PathBuf;
use std::str::FromStr;

pub const USAGE: &str = "\
Usage: mitcad-testrun --build DIR [--measure | --schedule] [options]
       mitcad-testrun --ui-cap [--ui-max N] [--profiles FILE]
       mitcad-testrun --ui-rooms [--profiles FILE]
       mitcad-testrun --record-ui FILE [--ui-max N] [--profiles FILE]
       mitcad-testrun --cluster-nodes [--cluster DIR]
       mitcad-testrun --on-node ADDRESS --log FILE [--time-limit SECS] -- COMMAND [ARGS...]
       mitcad-testrun --step-on-node --log FILE [--node-least SIZE] [--node-memory SIZE] [--node-wait SECS] [--queue] -- COMMAND [ARGS...]
       mitcad-testrun --serve [--cluster DIR] [--queue-socket FILE] [--queue-state FILE]
       mitcad-testrun --queue-ping [--queue-socket FILE]
       mitcad-testrun --queue-install [--queue-program FILE] [--queue-socket FILE]
       mitcad-testrun --queue-ui FILE [--queue-host ADDRESS...] [--ui-max N] [--queue-done]
       mitcad-testrun --crash-backtraces --tag TAG --since SECONDS --out PREFIX [--dir DIR]... [--log FILE]...
       mitcad-testrun --crash-on-purpose segv|abort

Runs the build tree's ctests, each as its own `ctest -R ^name$`, measures
each (wall and CPU time, peak memory, the kind of result) and keeps the
machine's profiles and failure scores between runs.

Modes:
  --measure             a fixed number of tests at once (-j), records only
                        (the default)
  --schedule            by a memory budget and a CPU gate: longest first
                        with complementary pairing, a priority lane for the
                        tests with the highest failure scores, hard memory
                        limits, a rerun alone after a memory limit
  --dry-run             lists the tests with their predictions; runs nothing
  --ui-cap              prints the UI entries this machine runs at once: the
                        bound (--ui-max, else MITCAD_UI_JOBS), else 'no cap
                        (memory budget)'; a test that fails
                        beside others and passes alone lowers its own room
                        (--ui-rooms), never this cap; runs nothing
  --ui-rooms            prints each UI entry's learnt room (name, the other
                        UI entries it may have beside it; tab-separated, a
                        line each); runs nothing
  --record-ui FILE      adds UI runs that tools/check-all.sh ran itself (a
                        line each: name, exit status, seconds, other UI
                        entries beside it, tab-separated; then optionally
                        its host, its CPU seconds and the seconds it waited
                        for a processor) to the profiles
                        and learns their rooms from them; writes their
                        steps over 1 s from their logs beside FILE
                        (<name>.log) into ui-slow-steps.tsv there

Selection (passed to ctest): -R REGEX, -E REGEX, -L REGEX, -LE REGEX
  --exclude-from-file FILE
                        not the tests the file names, one exact name a line,
                        any number of them (as ctest's option of this name);
                        a setup or cleanup test of a fixture that a selected
                        test requires runs all the same
  --tests-from FILE     only the tests the file names, one exact name a line,
                        with the setup and cleanup tests of their fixtures
                        (within the selection above; no expression to grow
                        too big); a list that names none of the build
                        tree's tests is an error, never an empty run
  --extra-slow          runs the tests labelled extra-slow too, which every
                        run leaves out by default (a line names them)
  --only-extra-slow     runs only the tests labelled extra-slow (with their
                        fixtures' setup and cleanup tests)
  -C CONFIG            ctest's configuration (multi-configuration builds)
  --ctest PROGRAM       the ctest to run (default: ctest)

Options:
  -j, --jobs N          measure: tests at once (default: the cores / 2);
                        schedule: the most tests at once (default: the cores
                        once most tests have a history, else the cores / 2)
  --profiles FILE       the profile file (default: MITCAD_TEST_PROFILES, else
                        ~/.mitcad/test-profiles.json)
  --profiles-also FILE  the selected tests' histories in this profile file
                        too, read only: the newer runs and corpus files of
                        the two files count (the corpus run on a cluster
                        node: this machine's beside the nodes', mitcad#4759)
  --out DIR            logs, status file and report (default: BUILD/testrun)
  --no-record           leaves the profile file as it is
  --memory-budget X     a share of the memory (0.85, 85%) or a size (24G,
                        used as given); default 0.85 of MITCAD_TEST_MEMORY,
                        else of the larger of the physical memory and (on
                        Windows) the commit limit. A VM with dynamic memory
                        should give a size here or in MITCAD_TEST_MEMORY.
                        free (bare metal): what the machine has available
                        less --memory-reserve, read again before each test
                        starts, at most 0.85 of the memory as above
  --memory-reserve SIZE with --memory-budget free: the memory left to the
                        desktop and other jobs (default the larger of 4G
                        and a tenth of the machine's memory)
  --memory-floor SIZE   schedule: no test starts while the machine has less
                        memory available (default 1.5G)
  --cpu-gate F          no test starts above this load (default 0.9); on the
                        cluster's nodes its folder's `cpu-gate` where set
  --sensitive-load F    timing-sensitive tests start below it (default 0.7);
                        schedule: a test that failed at it or above runs
                        again once below it, and is timing-sensitive when it
                        passes there
  --sensitive-max N     timing-sensitive tests at once (default 2)
  --sensitive PATTERN   tests timing-sensitive from the start (a * matches
                        anything; repeatable), e.g. 'app.ui-*'
  --ui-max N            the most UI entries at once (default:
                        MITCAD_UI_JOBS): opts in to that cap, to each UI
                        entry's learnt room and to the rerun alone of a UI
                        entry that failed beside others; without either no
                        UI cap or room applies, only the memory budget (the
                        rooms are still learnt)
  --lane-share F        the budget's share kept for the lane (default 0.2)
  --lane-score N        the failure score that puts a test in the lane
                        (default 1)
  --changed FILE        the changed files, a path a line (git diff
                        --name-only): their tests join the lane
  --corpus-children     each corpus test with a history of its files gets
                        its children at once (MITCAD_CORPUS_JOBS) and their
                        memory limit (MITCAD_CORPUS_MEMORY) from it, all
                        of them within the cores and the budget; the others
                        keep the caller's (the files' times are recorded
                        and handed back either way)
  --margin F            the predicted peak memory's margin (default 1.25)
  --limit-factor F      schedule: each test's hard memory limit as a multiple
                        of its history's p90 peak or its kind's guess, at
                        least 4G; none for RUN_SERIAL tests, a history
                        spread over 4x, or a rerun (default 2; 0: no limits)
  --default-memory SIZE a test with no history and no siblings with one,
                        of no known kind (default 512M; UI tests 1G, corpus
                        tests 2G)
  --default-cores N     (default 1; corpus tests 2)
  --default-wall SECS   (default 60)
  --disk-floor SIZE     no test starts below this free disk (default 10G)
  --no-cgroup           Linux: no systemd scopes (rusage only)
  --built-beside NAME   the test's work already runs beside this run (the
                        check script's crates' test build, started with the
                        build step; repeatable): it is predicted light, so
                        that it starts at once and waits for that work
                        without holding memory for it, and its run is not
                        recorded in its profile
  --built-beside-phase FILE
                        the state file of that work (the check script's
                        check-logs/cargo-tests.phase, mitcad#3025): while
                        its first word is 'planning' or 'running' the tests
                        named --built-beside do not start, so that one such
                        build runs at a time; then they find it done; after
                        it failed (or its writer, the second word's
                        process, is gone) they are not run

A release gate's full run (mitcad#1822):
  --release-passed DIR  the folder of the release gates' passes, outside
                        every build folder: a geometry* test whose
                        fingerprint (what it is built from and runs) passed
                        in an earlier release gate of this platform
                        (DIR/<platform>/<test>) is skipped; the report and
                        OUT/release-skipped.tsv name each with the release it
                        last passed in, and the passes of this run are kept
  --release-tag TAG     this gate's release and RC (0.63.0-rc1), kept with
                        its passes (needed with --release-passed)
  --all-geometry        runs every geometry* test (their passes are kept)

Cluster nodes (mitcad#2843; Linux, --schedule):
  --cluster DIR         the cluster's folder (default: MITCAD_CLUSTER); while
                        its switch DIR/enabled exists and DIR/nodes.txt
                        lists nodes (ip mac hostname seen) that answer, tests
                        that fit a node also run on the nodes over ssh (the
                        build tree at the same path); otherwise as without
  --no-cluster          runs everything here, whatever the switch says
  --no-node ADDRESS     leaves that node (address or name) out of this run,
                        for the caller's own work there (the check script's
                        UI tests beside its ctest step; repeatable)
  --node-reserve SIZE   the memory each node keeps for itself (default 2G)
  --local-first         the machine of the run first, the nodes only for what
                        does not start here (default: the nodes first, this
                        machine for what cannot go to a node or what no node
                        takes now; also MITCAD_CLUSTER_LOCAL_FIRST=1)
  --cluster-nodes     prints the nodes that take work now (address and
                        name, tab-separated, a line each; nothing with the
                        switch off); runs nothing
  --on-node ADDRESS     runs the command after -- on that node in this
                        folder with this environment, its output into
                        --log FILE, and exits with its status, or 75 when
                        the node was lost (run it elsewhere then)
  --time-limit SECS     with --on-node: the command's time limit, kept on
                        the node: its wait for a processor does not count,
                        up to three times SECS by the clock; it is ended
                        with SIGTERM, 30 s later killed, and the exit status
                        is 124
  --crash-backtraces    (first) the backtrace of every thread of each core
                        dump of the processes tagged TAG since SECONDS,
                        read by gdb, as PREFIX.crash-<n>.txt (mitcad#5742;
                        the Linux UI test library's call); prints each
  --crash-on-purpose    (first) segv or abort: starts a second thread and
                        ends by that signal in a frame of its own name, the
                        crash self-test's child (mitcad#5782,
                        tools/check-crash-backtraces.sh)
  --step-on-node       runs the command after -- (a heavy step of the
                        check script: the build, clippy, the crates' test
                        build, the corpus run; mitcad#2995) on a free node
                        in this folder with this environment, its output
                        into --log FILE: the least loaded node with at least
                        --node-least SIZE (default 13G; at most what the
                        largest node may give) available and no
                        other step on it (a lock per node in the cluster's
                        folder, locks/), in a systemd scope of --node-memory
                        SIZE (default: the node's memory less
                        --node-reserve); exits with its status, or 75 when
                        it did not run there (no cluster, no free node, the
                        node lost, killed for memory): run it here then
  --node-wait SECS      with --step-on-node: when no node takes the step
                        now, it waits up to SECS for one (default 0); with
                        --queue the cluster's test queue holds a node for
                        it (its claim that floor less --node-reserve,
                        only a node) until one has the room (mitcad#4759)
  --memory-need         prints what the selected tests need on one host to
                        end as early as with all of them at once (by their
                        predictions, longest first), with the runner's own,
                        the bytes alone on the last line; runs nothing

One test queue for the cluster (mitcad#2906; Unix):
  --serve               runs the queue: a service that places the ready
                        entries of every check that asks it on the nodes
                        (--cluster, else MITCAD_CLUSTER) and this machine,
                        the oldest check's first; its state in
                        --queue-state FILE (default: state/queue.json in
                        the cluster's folder, else beside the socket);
                        while this machine's I/O pressure is high it adds
                        what loads the disks to the cluster's
                        state/activity.log (Linux)
  --queue               a --schedule run places its tests through the queue
                        (and runs them itself, as without it); without an
                        answer it schedules them on its own
  --no-queue            never through the queue
  --queue-socket FILE   the queue's socket (default: MITCAD_TEST_QUEUE, else
                        ~/.cache/mitcad/mitcad-testrun-queue.sock)
  --queue-check ID      the check the run belongs to (default:
                        MITCAD_QUEUE_CHECK, else the build folder), and
  --queue-since SECS    since when it runs, seconds since 1970 (default:
                        MITCAD_QUEUE_SINCE, else now): the oldest check's
                        entries are placed first
  --queue-pid PID       the client's process (default: the runner's own):
                        its entries go when it has ended
  --queue-ping          prints the queue's line; exit 3 when it does not
                        answer
  --queue-ui FILE       places the check script's UI entries: the file's
                        lines (tab-separated) 'ready NAME SECONDS ROOM HERE
                        RERUN' and 'running NAME HOST ROOM RERUN'; prints
                        'NAME<TAB>HOST' for each to start now (host 'local'
                        or a node as --queue-host named it) and
                        'beside<TAB>NAME<TAB>N' for each running one with N
                        other UI entries on its host; exit 3 when the queue
                        does not answer
  --queue-host ADDRESS  a node the UI entries may use (repeatable)
  --queue-done          with --queue-ui: the UI step has ended
  --queue-install       installs this runner as the queue's program (the
                        one the queue names): the queue ends once no check
                        asks it and its user service starts the new one,
                        with this runner's placement rules
  --queue-program FILE  with --queue-install: the program to replace, for
                        a queue that does not name it
  --cargo-messages DIR  the folder where a cargo test build beside the run
                        writes its messages (MITCAD_CARGO_MESSAGES of
                        core/cargo-tests.cmake; repeatable): the crates'
                        tests start as their crate's test binaries are
                        linked
  --build-gate FILE     the caller's build step runs beside the run
                        (mitcad#2964): until FILE reads 'ok' only the
                        early tests start (a crate's tests whose binaries
                        cargo has linked, of a crate that does not link
                        the C++ bridge and with no variable naming the
                        build folder); 'failed' stops the running tests and
                        leaves the rest not run
  --node-only SECS      with --queue: for the first SECS of the run its
                        tests are node-only entries of the queue (the check
                        script's corpus step, mitcad#4802): each waits for a
                        node, which the queue holds for it as for a long
                        entry, and none starts on the machine of the runs;
                        a planned corpus test's children fit one node.
                        After SECS the machine of the runs may take its
                        tests predicted below 75 s (one predicted longer
                        stays node-only, mitcad#4897), and at any time a
                        rerun, a test lost twice or a fixture's";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Measure,
    Schedule,
}

/// The memory budget: a share of the machine's memory, or bytes, or what
/// the machine has free (mitcad#872).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Budget {
    Share(f64),
    Bytes(u64),
    /// Bare metal: the memory available now less a reserve, read again
    /// before each test starts (`schedule::free_budget`); `bytes` is its
    /// cap, `FREE_CAP` of the memory.
    Free,
}

/// The share of the memory the free budget never goes above.
pub const FREE_CAP: f64 = 0.85;

impl Budget {
    pub fn bytes(self, memory: u64) -> u64 {
        match self {
            Budget::Share(share) => (memory as f64 * share) as u64,
            Budget::Bytes(bytes) => bytes,
            Budget::Free => (memory as f64 * FREE_CAP) as u64,
        }
    }

    /// The share of the memory it is, where it follows the memory (a
    /// share, or the free budget's cap).
    pub fn share(self) -> Option<f64> {
        match self {
            Budget::Share(share) => Some(share),
            Budget::Free => Some(FREE_CAP),
            Budget::Bytes(_) => None,
        }
    }
}

/// The reserve the free budget leaves when none is given: the larger of
/// 4 GiB and a tenth of the machine's memory.
pub fn default_reserve(machine: u64) -> u64 {
    (machine / 10).max(4 << 30)
}

/// The memory a share budget is taken of: `MITCAD_TEST_MEMORY` when set,
/// else the larger of the physical memory and the commit limit (a VM
/// with dynamic memory has only its current assignment as physical
/// memory), else 16 GiB.
pub fn budget_basis(variable: Option<u64>, physical: Option<u64>, commit: Option<u64>) -> u64 {
    if let Some(memory) = variable {
        return memory;
    }
    match (physical, commit) {
        (Some(p), Some(c)) => p.max(c),
        (Some(m), None) | (None, Some(m)) => m,
        (None, None) => 16 << 30,
    }
}

/// `MITCAD_TEST_MEMORY` as a size; a value that is not one is ignored
/// with a warning.
pub fn memory_variable() -> Option<u64> {
    let text = std::env::var("MITCAD_TEST_MEMORY").ok()?;
    match parse_size(&text) {
        Ok(memory) if memory > 0 => Some(memory),
        _ => {
            eprintln!("testrun: MITCAD_TEST_MEMORY={text} is not a size; ignored");
            None
        }
    }
}

/// The tests at once when -j is not given: measuring, half the cores
/// (never slower than ctest -j at that); scheduling, all the cores once
/// at least half the tests have a history, else half of them, so that a
/// first run with cautious predictions still runs as many as ctest -j.
pub fn default_jobs(cores: usize, scheduling: bool, known: usize, total: usize) -> usize {
    let half = (cores / 2).max(1);
    if scheduling && known * 2 >= total && total > 0 {
        cores.max(1)
    } else {
        half
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    pub build: PathBuf,
    pub mode: Mode,
    pub dry_run: bool,
    pub jobs: Option<usize>,
    /// ctest's selection arguments, as given.
    pub select: Vec<String>,
    /// A file of test names, one a line (`ctest::select_named`).
    pub tests_from: Option<PathBuf>,
    /// A file of test names to leave out, one a line (`ctest::leave_out`).
    pub exclude_from: Option<PathBuf>,
    /// The `extra-slow` tests (mitcad#5264): left out, `--extra-slow`
    /// added, `--only-extra-slow` only they (`ctest::split_extra_slow`).
    pub extra_slow: crate::ctest::ExtraSlow,
    pub config: Option<String>,
    pub ctest: String,
    pub profiles: Option<PathBuf>,
    /// `--profiles-also`: a second profile file whose histories of the
    /// selected tests count where they are newer (`profile::fresher`,
    /// mitcad#4759); never written.
    pub profiles_also: Option<PathBuf>,
    pub out: Option<PathBuf>,
    pub record: bool,
    pub memory_budget: Budget,
    /// With `Budget::Free`: the memory left to the rest of the machine
    /// (None: `default_reserve`).
    pub memory_reserve: Option<u64>,
    pub memory_floor: u64,
    pub cpu_gate: f64,
    pub sensitive_load: f64,
    pub sensitive_max: usize,
    pub sensitive: Vec<String>,
    pub lane_share: f64,
    pub lane_score: f64,
    pub changed: Option<PathBuf>,
    /// Plans the corpus tests' children from their files' history
    /// (`corpus`).
    pub corpus_children: bool,
    /// The bound of the UI entries at once (`concurrency::bound`).
    pub ui_max: Option<usize>,
    /// Prints the machine's UI entries at once and runs nothing.
    pub ui_cap: bool,
    /// Prints the UI entries' learnt rooms and runs nothing.
    pub ui_rooms: bool,
    /// UI runs of check-all to record and learn from; runs nothing.
    pub record_ui: Option<PathBuf>,
    pub margin: f64,
    pub limit_factor: f64,
    pub default_memory: u64,
    pub default_cores: f64,
    pub default_wall: f64,
    pub disk_floor: u64,
    pub cgroups: bool,
    /// A release gate's passes (`fingerprint`): the folder, this gate's
    /// release and RC, and whether every geometry test runs anyway.
    pub release_passed: Option<PathBuf>,
    pub release_tag: Option<String>,
    pub all_geometry: bool,
    /// The cluster's folder (`cluster::folder`), unless `--no-cluster`.
    pub cluster: Option<PathBuf>,
    pub no_cluster: bool,
    /// The memory each node keeps for itself.
    pub node_reserve: u64,
    /// The old placement (mitcad#2870): this machine first, a node only
    /// when nothing more starts here (`cluster::local_first`).
    pub local_first: bool,
    /// Prints the nodes that take work; runs nothing.
    pub cluster_nodes: bool,
    /// The node's side of a test on a node (`remote::node_exec`).
    pub node_exec: bool,
    /// `--on-node`: the node, the log and the command (`remote::on_node`).
    pub on_node: Option<String>,
    /// `--time-limit`: the time limit of `--on-node`'s command, seconds (W-540).
    pub time_limit: Option<f64>,
    pub log: Option<PathBuf>,
    pub command: Vec<String>,
    /// `--built-beside`: tests whose work the caller runs beside the run
    /// (check-all's crates' test build started with the build step,
    /// mitcad#2886): predicted light, their runs not recorded.
    pub built_beside: Vec<String>,
    /// `--no-node`: the cluster nodes (address or name) the caller keeps
    /// for its own work (check-all's UI tests beside the ctest step,
    /// mitcad#2886).
    pub no_nodes: Vec<String>,
    /// The cluster's test queue (mitcad#2906, `queue`): `--serve` runs it,
    /// `--queue` places this run's tests through it, `--no-queue` never;
    /// `--queue-ping` asks whether it answers, `--queue-ui` places the
    /// check script's UI entries (`--queue-done`: its UI step has ended).
    pub serve: bool,
    pub queue: bool,
    pub no_queue: bool,
    pub queue_ping: bool,
    pub queue_ui: Option<PathBuf>,
    pub queue_done: bool,
    /// `--queue-install`: this runner becomes the queue's program
    /// (mitcad#4054, `queue::install_command`), the one the queue names or
    /// `--queue-program`.
    pub queue_install: bool,
    pub queue_program: Option<PathBuf>,
    /// The queue's socket (`queue::socket_path`) and its state file.
    pub queue_socket: Option<PathBuf>,
    pub queue_state: Option<PathBuf>,
    /// The check a client belongs to, since when it runs, its process,
    /// and the nodes the check script's UI step may use.
    pub queue_check: Option<String>,
    pub queue_since: Option<u64>,
    pub queue_pid: Option<u32>,
    pub queue_hosts: Vec<String>,
    /// `--cargo-messages`: folders where a cargo test build beside the run
    /// writes its messages (`crates`), so that the crates' tests start as
    /// their binaries are linked.
    pub cargo_messages: Vec<PathBuf>,
    /// `--build-gate`: the state file of the caller's build step running
    /// beside the run (mitcad#2964, `gate`): until it reads `ok` only the
    /// early tests start.
    pub build_gate: Option<PathBuf>,
    /// `--step-on-node`: a heavy step of the check script on a free node
    /// (mitcad#2995, `step_node`), with `--log` and the command; the memory
    /// a node must have available and the step's memory limit there.
    pub step_on_node: bool,
    pub node_least: u64,
    pub node_memory: Option<u64>,
    /// `--node-wait`: how long a step waits for a node when none takes it
    /// now, seconds (mitcad#4759; 0: it runs here at once).
    pub node_wait: u64,
    /// `--memory-need`: prints what the selected tests need on one host
    /// (`step_node::need`); a dry run (mitcad#4759).
    pub memory_need: bool,
    /// `--built-beside-phase`: the state file of the work `--built-beside`
    /// names (mitcad#3025, `gate::beside_read`): while it says that work
    /// still builds, those tests do not start.
    pub built_beside_phase: Option<PathBuf>,
    /// `--node-only`: for how many seconds from the run's start its tests
    /// are node-only entries of the queue (mitcad#4802, the corpus step's
    /// tests spread over the nodes); None: as any run's.
    pub node_only: Option<u64>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            build: PathBuf::new(),
            mode: Mode::Measure,
            dry_run: false,
            jobs: None,
            select: Vec::new(),
            tests_from: None,
            exclude_from: None,
            extra_slow: crate::ctest::ExtraSlow::Leave,
            config: None,
            ctest: "ctest".to_owned(),
            profiles: None,
            profiles_also: None,
            out: None,
            record: true,
            memory_budget: Budget::Share(0.85),
            memory_reserve: None,
            memory_floor: 3 << 29,
            cpu_gate: 0.9,
            sensitive_load: 0.7,
            sensitive_max: 2,
            sensitive: Vec::new(),
            lane_share: 0.2,
            lane_score: 1.0,
            changed: None,
            corpus_children: false,
            ui_max: None,
            ui_cap: false,
            ui_rooms: false,
            record_ui: None,
            margin: 1.25,
            limit_factor: 2.0,
            default_memory: 512 << 20,
            default_cores: 1.0,
            default_wall: 60.0,
            disk_floor: 10 << 30,
            cgroups: true,
            release_passed: None,
            release_tag: None,
            all_geometry: false,
            cluster: None,
            no_cluster: false,
            node_reserve: crate::cluster::DEFAULT_RESERVE,
            local_first: false,
            cluster_nodes: false,
            node_exec: false,
            on_node: None,
            time_limit: None,
            log: None,
            command: Vec::new(),
            built_beside: Vec::new(),
            no_nodes: Vec::new(),
            serve: false,
            queue: false,
            no_queue: false,
            queue_ping: false,
            queue_ui: None,
            queue_done: false,
            queue_install: false,
            queue_program: None,
            queue_socket: None,
            queue_state: None,
            queue_check: None,
            queue_since: None,
            queue_pid: None,
            queue_hosts: Vec::new(),
            cargo_messages: Vec::new(),
            build_gate: None,
            step_on_node: false,
            node_least: crate::step_node::DEFAULT_LEAST,
            node_memory: None,
            node_wait: 0,
            memory_need: false,
            built_beside_phase: None,
            node_only: None,
        }
    }
}

/// A size: bytes, or with K, M, G or T (powers of 1024; a trailing B or iB
/// allowed).
pub fn parse_size(text: &str) -> Result<u64, String> {
    let upper = text.trim().to_ascii_uppercase();
    let upper = upper.trim_end_matches("IB").trim_end_matches('B');
    let (digits, shift) = match upper.chars().next_back() {
        Some('K') => (&upper[..upper.len() - 1], 10),
        Some('M') => (&upper[..upper.len() - 1], 20),
        Some('G') => (&upper[..upper.len() - 1], 30),
        Some('T') => (&upper[..upper.len() - 1], 40),
        _ => (upper, 0),
    };
    let value: f64 = digits
        .trim()
        .parse()
        .map_err(|_| format!("not a size: {text}"))?;
    if !value.is_finite() || value < 0.0 {
        return Err(format!("not a size: {text}"));
    }
    Ok((value * (1u64 << shift) as f64) as u64)
}

/// The budget: a share (0.85 or 85%), a size (24G) or "free".
pub fn parse_budget(text: &str) -> Result<Budget, String> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("free") {
        return Ok(Budget::Free);
    }
    if let Some(percent) = text.strip_suffix('%') {
        let share: f64 = percent
            .parse()
            .map_err(|_| format!("not a share: {text}"))?;
        return Ok(Budget::Share(share / 100.0));
    }
    let share = text.parse::<f64>().ok().filter(|s| *s <= 1.0);
    if let Some(share) = share {
        return Ok(Budget::Share(share));
    }
    parse_size(text).map(Budget::Bytes)
}

fn number<T: FromStr>(text: &str, name: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("{name}: not a number: {text}"))
}

/// The options of the command line (without the program's name).
pub fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut build = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let name = arg.as_str();
        // `--on-node`'s command: everything after it.
        if name == "--" {
            o.command = it.by_ref().cloned().collect();
            break;
        }
        let mut value = || {
            it.next()
                .map(String::as_str)
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match name {
            "--build" => build = Some(PathBuf::from(value()?)),
            "--measure" => o.mode = Mode::Measure,
            "--schedule" => o.mode = Mode::Schedule,
            "--dry-run" => o.dry_run = true,
            "-j" | "--jobs" => o.jobs = Some(number(value()?, name)?),
            "-R" | "-E" | "-L" | "-LE" => {
                let pattern = value()?;
                o.select.push(name.to_owned());
                o.select.push(pattern.to_owned());
            }
            "--exclude-from-file" => o.exclude_from = Some(PathBuf::from(value()?)),
            "--tests-from" => o.tests_from = Some(PathBuf::from(value()?)),
            "--extra-slow" => o.extra_slow = crate::ctest::ExtraSlow::Add,
            "--only-extra-slow" => o.extra_slow = crate::ctest::ExtraSlow::Only,
            "-C" => o.config = Some(value()?.to_owned()),
            "--ctest" => o.ctest = value()?.to_owned(),
            "--profiles" => o.profiles = Some(PathBuf::from(value()?)),
            "--profiles-also" => o.profiles_also = Some(PathBuf::from(value()?)),
            "--out" => o.out = Some(PathBuf::from(value()?)),
            "--no-record" => o.record = false,
            "--memory-budget" => o.memory_budget = parse_budget(value()?)?,
            "--memory-reserve" => o.memory_reserve = Some(parse_size(value()?)?),
            "--memory-floor" => o.memory_floor = parse_size(value()?)?,
            "--cpu-gate" => o.cpu_gate = number(value()?, name)?,
            "--sensitive-load" => o.sensitive_load = number(value()?, name)?,
            "--sensitive-max" => o.sensitive_max = number(value()?, name)?,
            "--sensitive" => o.sensitive.push(value()?.to_owned()),
            "--lane-share" => o.lane_share = number(value()?, name)?,
            "--lane-score" => o.lane_score = number(value()?, name)?,
            "--changed" => o.changed = Some(PathBuf::from(value()?)),
            "--corpus-children" => o.corpus_children = true,
            "--ui-max" => o.ui_max = Some(number(value()?, name)?),
            "--ui-cap" => o.ui_cap = true,
            "--ui-rooms" => o.ui_rooms = true,
            "--record-ui" => o.record_ui = Some(PathBuf::from(value()?)),
            "--margin" => o.margin = number(value()?, name)?,
            "--limit-factor" => o.limit_factor = number(value()?, name)?,
            "--default-memory" => o.default_memory = parse_size(value()?)?,
            "--default-cores" => o.default_cores = number(value()?, name)?,
            "--default-wall" => o.default_wall = number(value()?, name)?,
            "--disk-floor" => o.disk_floor = parse_size(value()?)?,
            "--no-cgroup" => o.cgroups = false,
            "--release-passed" => o.release_passed = Some(PathBuf::from(value()?)),
            "--release-tag" => o.release_tag = Some(value()?.to_owned()),
            "--all-geometry" => o.all_geometry = true,
            "--cluster" => o.cluster = Some(PathBuf::from(value()?)),
            "--no-cluster" => o.no_cluster = true,
            "--node-reserve" => o.node_reserve = parse_size(value()?)?,
            "--local-first" => o.local_first = true,
            "--cluster-nodes" => o.cluster_nodes = true,
            "--node-exec" => o.node_exec = true,
            "--on-node" => o.on_node = Some(value()?.to_owned()),
            "--time-limit" => o.time_limit = Some(number(value()?, name)?),
            "--log" => o.log = Some(PathBuf::from(value()?)),
            "--built-beside" => o.built_beside.push(value()?.to_owned()),
            "--no-node" => o.no_nodes.push(value()?.to_owned()),
            "--serve" => o.serve = true,
            "--queue" => o.queue = true,
            "--no-queue" => o.no_queue = true,
            "--queue-ping" => o.queue_ping = true,
            "--queue-ui" => o.queue_ui = Some(PathBuf::from(value()?)),
            "--queue-done" => o.queue_done = true,
            "--queue-install" => o.queue_install = true,
            "--queue-program" => o.queue_program = Some(PathBuf::from(value()?)),
            "--queue-socket" => o.queue_socket = Some(PathBuf::from(value()?)),
            "--queue-state" => o.queue_state = Some(PathBuf::from(value()?)),
            "--queue-check" => o.queue_check = Some(value()?.to_owned()),
            "--queue-since" => o.queue_since = Some(number(value()?, name)?),
            "--queue-pid" => o.queue_pid = Some(number(value()?, name)?),
            "--queue-host" => o.queue_hosts.push(value()?.to_owned()),
            "--cargo-messages" => o.cargo_messages.push(PathBuf::from(value()?)),
            "--build-gate" => o.build_gate = Some(PathBuf::from(value()?)),
            "--step-on-node" => o.step_on_node = true,
            "--node-least" => o.node_least = parse_size(value()?)?,
            "--node-memory" => o.node_memory = Some(parse_size(value()?)?),
            "--node-wait" => o.node_wait = number(value()?, name)?,
            "--memory-need" => {
                o.memory_need = true;
                o.dry_run = true;
            }
            "--built-beside-phase" => o.built_beside_phase = Some(PathBuf::from(value()?)),
            "--node-only" => o.node_only = Some(number(value()?, name)?),
            _ => return Err(format!("unknown option {name}")),
        }
    }
    if o.on_node.is_some() && (o.log.is_none() || o.command.is_empty()) {
        return Err("--on-node needs --log FILE and a command after --".into());
    }
    if let Some(limit) = o.time_limit {
        if o.on_node.is_none() {
            return Err("--time-limit needs --on-node".into());
        }
        if !limit.is_finite() || limit <= 0.0 {
            return Err("--time-limit must be above 0".into());
        }
    }
    if o.step_on_node && (o.log.is_none() || o.command.is_empty()) {
        return Err("--step-on-node needs --log FILE and a command after --".into());
    }
    if o.node_memory == Some(0) {
        return Err("--node-memory must be above 0".into());
    }
    // --ui-cap and --record-ui read and write only the profiles; the
    // cluster's commands need no build tree either.
    let profiles_only = o.ui_cap
        || o.ui_rooms
        || o.record_ui.is_some()
        || o.cluster_nodes
        || o.node_exec
        || o.on_node.is_some()
        || o.step_on_node
        || o.serve
        || o.queue_ping
        || o.queue_ui.is_some()
        || o.queue_done
        || o.queue_install;
    o.build = match build {
        Some(build) => build,
        None if profiles_only => PathBuf::new(),
        None => return Err("--build DIR is needed".into()),
    };
    if o.jobs == Some(0) {
        return Err("-j must be at least 1".into());
    }
    if o.ui_max == Some(0) {
        return Err("--ui-max must be at least 1".into());
    }
    let tag_ok = |tag: &String| !tag.is_empty() && !tag.contains(['\t', '\n', '\r']);
    match (&o.release_passed, &o.release_tag) {
        (Some(_), Some(tag)) if !tag_ok(tag) => return Err(format!("not a release: {tag}")),
        (Some(_), None) => return Err("--release-passed needs --release-tag".into()),
        (None, Some(_)) => return Err("--release-tag needs --release-passed".into()),
        _ => {}
    }
    if o.all_geometry && o.release_passed.is_none() {
        return Err("--all-geometry needs --release-passed".into());
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn sizes_parse() {
        assert_eq!(parse_size("12G"), Ok(12 << 30));
        assert_eq!(parse_size("1536M"), Ok(1536 << 20));
        assert_eq!(parse_size("1.5GiB"), Ok(3 << 29));
        assert_eq!(parse_size("800k"), Ok(800 << 10));
        assert_eq!(parse_size("4096"), Ok(4096));
        assert!(parse_size("lots").is_err());
        assert!(parse_size("-1G").is_err());
    }

    #[test]
    fn budgets_parse() {
        assert_eq!(parse_budget("0.85"), Ok(Budget::Share(0.85)));
        assert_eq!(parse_budget("85%"), Ok(Budget::Share(0.85)));
        assert_eq!(parse_budget("24G"), Ok(Budget::Bytes(24 << 30)));
        assert_eq!(Budget::Share(0.5).bytes(1000), 500);
        assert_eq!(Budget::Bytes(7).bytes(1000), 7);
        assert_eq!(parse_budget("free"), Ok(Budget::Free));
        assert_eq!(parse_budget(" Free "), Ok(Budget::Free));
        // The free budget's cap is a share of the memory.
        assert_eq!(Budget::Free.bytes(1000), 850);
        assert_eq!(Budget::Free.share(), Some(FREE_CAP));
        assert_eq!(Budget::Bytes(7).share(), None);
    }

    #[test]
    fn the_free_budget_keeps_a_reserve() {
        let gib = |n: u64| n << 30;
        // At least 4 GiB, a tenth of a large machine.
        assert_eq!(default_reserve(gib(16)), gib(4));
        assert_eq!(default_reserve(gib(60)), gib(6));
        let o = parse(&args(
            "--build b --schedule --memory-budget free --memory-reserve 8G",
        ))
        .unwrap();
        assert_eq!(o.memory_budget, Budget::Free);
        assert_eq!(o.memory_reserve, Some(gib(8)));
        assert_eq!(parse(&args("--build b")).unwrap().memory_reserve, None);
    }

    #[test]
    fn the_budget_is_taken_of_the_largest_memory_known() {
        let gib = |n: u64| n << 30;
        // A VM with dynamic memory: 6.2 GiB assigned, a 24 GiB commit limit.
        let assigned = Some(gib(6));
        assert_eq!(budget_basis(None, assigned, Some(gib(24))), gib(24));
        assert_eq!(budget_basis(None, Some(gib(32)), Some(gib(20))), gib(32));
        assert_eq!(budget_basis(None, Some(gib(8)), None), gib(8));
        assert_eq!(budget_basis(None, None, None), gib(16));
        // MITCAD_TEST_MEMORY wins over what the system says.
        assert_eq!(
            budget_basis(Some(gib(28)), assigned, Some(gib(40))),
            gib(28)
        );
        // An absolute budget ignores the basis altogether.
        let basis = budget_basis(None, assigned, None);
        assert_eq!(Budget::Bytes(gib(24)).bytes(basis), gib(24));
        assert_eq!(Budget::Share(0.5).bytes(basis), gib(3));
    }

    #[test]
    fn a_first_run_runs_as_many_as_ctest_j() {
        // Measuring: half the cores.
        assert_eq!(default_jobs(16, false, 0, 500), 8);
        assert_eq!(default_jobs(16, false, 500, 500), 8);
        assert_eq!(default_jobs(1, false, 0, 10), 1);
        // Scheduling with little history: half the cores; with most: all.
        assert_eq!(default_jobs(16, true, 10, 500), 8);
        assert_eq!(default_jobs(16, true, 250, 500), 16);
        assert_eq!(default_jobs(16, true, 0, 0), 8);
    }

    #[test]
    fn command_lines_parse() {
        let o = parse(&args("--build b --schedule -j 6 -R ^core -E corpus -L ui")).unwrap();
        assert_eq!(o.build, PathBuf::from("b"));
        assert_eq!(o.mode, Mode::Schedule);
        assert_eq!(o.jobs, Some(6));
        assert_eq!(o.select, args("-R ^core -E corpus -L ui"));
        assert_eq!(o.tests_from, None);
        let o = parse(&args(
            "--build b --schedule --tests-from plan.txt -E corpus",
        ))
        .unwrap();
        assert_eq!(o.tests_from, Some(PathBuf::from("plan.txt")));
        assert_eq!(o.select, args("-E corpus"));
        assert!(parse(&args("--build b --tests-from")).is_err());
        assert_eq!(o.exclude_from, None);
        // The names left out: the runner's own work, never ctest's argument.
        let o = parse(&args("--build b -E corpus --exclude-from-file out.txt")).unwrap();
        assert_eq!(o.exclude_from, Some(PathBuf::from("out.txt")));
        assert_eq!(o.select, args("-E corpus"));
        assert!(parse(&args("--build b --exclude-from-file")).is_err());
        // The extra-slow tests (mitcad#5264): left out unless asked for.
        use crate::ctest::ExtraSlow;
        assert_eq!(o.extra_slow, ExtraSlow::Leave);
        let o = parse(&args("--build b --schedule --extra-slow")).unwrap();
        assert_eq!(o.extra_slow, ExtraSlow::Add);
        let o = parse(&args("--build b --schedule --only-extra-slow")).unwrap();
        assert_eq!(o.extra_slow, ExtraSlow::Only);
        let o = parse(&args("--build b --memory-budget 20G --sensitive app.ui-*")).unwrap();
        assert_eq!(o.memory_budget, Budget::Bytes(20 << 30));
        assert_eq!(o.memory_floor, 3 << 29);
        assert_eq!(o.sensitive, ["app.ui-*"]);
        let o = parse(&args("--build b --memory-floor 2G")).unwrap();
        assert_eq!(o.memory_floor, 2 << 30);
        assert!(!o.corpus_children);
        assert_eq!(o.mode, Mode::Measure);
        let o = parse(&args("--build b --schedule --corpus-children")).unwrap();
        assert!(o.corpus_children);
        assert!(parse(&args("--schedule")).is_err());
        assert!(parse(&args("--build b --frobnicate")).is_err());
        assert!(parse(&args("--build b -j")).is_err());
        assert!(parse(&args("--build b -j 0")).is_err());
    }

    #[test]
    fn the_release_options_parse() {
        let o = parse(&args(
            "--build b --schedule --release-passed /r --release-tag 0.63.0-rc1 --all-geometry",
        ))
        .unwrap();
        assert_eq!(o.release_passed, Some(PathBuf::from("/r")));
        assert_eq!(o.release_tag.as_deref(), Some("0.63.0-rc1"));
        assert!(o.all_geometry);
        let o = parse(&args("--build b")).unwrap();
        assert!(o.release_passed.is_none() && !o.all_geometry);
        assert!(parse(&args("--build b --release-passed /r")).is_err());
        assert!(parse(&args("--build b --release-tag 0.63.0-rc1")).is_err());
        assert!(parse(&args("--build b --all-geometry")).is_err());
    }

    #[test]
    fn the_ui_options_parse() {
        let o = parse(&args("--build b --schedule --ui-max 12")).unwrap();
        assert_eq!(o.ui_max, Some(12));
        assert!(!o.ui_cap && o.record_ui.is_none());
        // The profile commands need no build tree.
        let o = parse(&args("--ui-rooms")).unwrap();
        assert!(o.ui_rooms && !o.ui_cap);
        let o = parse(&args("--ui-cap --ui-max 6")).unwrap();
        assert!(o.ui_cap);
        assert_eq!(o.build, PathBuf::new());
        let o = parse(&args("--record-ui runs.tsv --profiles p.json")).unwrap();
        assert_eq!(o.record_ui, Some(PathBuf::from("runs.tsv")));
        assert_eq!(o.profiles, Some(PathBuf::from("p.json")));
        assert_eq!(o.profiles_also, None);
        // The corpus run on a node: this machine's profiles too (mitcad#4759).
        let o = parse(&args(
            "--build b --schedule --profiles node.json --profiles-also here.json",
        ))
        .unwrap();
        assert_eq!(o.profiles, Some(PathBuf::from("node.json")));
        assert_eq!(o.profiles_also, Some(PathBuf::from("here.json")));
        assert!(parse(&args("--build b --profiles-also")).is_err());
        assert!(parse(&args("--build b --ui-max 0")).is_err());
        assert!(parse(&args("--ui-max 3")).is_err());
    }

    #[test]
    fn the_cluster_options_parse() {
        let o = parse(&args("--build b --schedule")).unwrap();
        assert!(o.cluster.is_none() && !o.no_cluster);
        assert_eq!(o.node_reserve, 2 << 30);
        let o = parse(&args("--build b --schedule --cluster /c --node-reserve 3G")).unwrap();
        assert_eq!(o.cluster, Some(PathBuf::from("/c")));
        assert_eq!(o.node_reserve, 3 << 30);
        assert!(parse(&args("--build b --no-cluster")).unwrap().no_cluster);
        // The nodes first unless --local-first (mitcad#2870).
        assert!(!o.local_first);
        assert!(
            parse(&args("--build b --schedule --local-first"))
                .unwrap()
                .local_first
        );
        // The cluster's commands need no build tree.
        assert!(parse(&args("--cluster-nodes")).unwrap().cluster_nodes);
        assert!(parse(&args("--node-exec")).unwrap().node_exec);
        let o = parse(&args(
            "--on-node 192.0.2.5 --log ui.log -- timeout 60 bash -c --log",
        ))
        .unwrap();
        assert_eq!(o.on_node.as_deref(), Some("192.0.2.5"));
        assert_eq!(o.log, Some(PathBuf::from("ui.log")));
        // Everything after -- is the command, options included.
        assert_eq!(o.command, args("timeout 60 bash -c --log"));
        assert!(parse(&args("--on-node 192.0.2.5 -- true")).is_err());
        assert!(parse(&args("--on-node 192.0.2.5 --log x")).is_err());
    }

    #[test]
    fn a_step_on_a_node_parses() {
        let o = parse(&args(
            "--step-on-node --log build.log -- cmake --build --preset dev",
        ))
        .unwrap();
        assert!(o.step_on_node);
        assert_eq!(o.log, Some(PathBuf::from("build.log")));
        assert_eq!(o.command, args("cmake --build --preset dev"));
        assert_eq!(o.node_least, 13 << 30);
        assert_eq!(o.node_memory, None);
        let o = parse(&args(
            "--step-on-node --node-least 8G --node-memory 40G --log c.log -- true",
        ))
        .unwrap();
        assert_eq!(o.node_least, 8 << 30);
        assert_eq!(o.node_memory, Some(40 << 30));
        assert_eq!(o.node_wait, 0);
        // Waiting for a node through the queue (mitcad#4759).
        let o = parse(&args(
            "--step-on-node --queue --node-wait 300 --log c.log -- true",
        ))
        .unwrap();
        assert_eq!(o.node_wait, 300);
        assert!(o.queue);
        assert!(parse(&args("--step-on-node --node-wait soon --log x -- true")).is_err());
        // The tests' need on one host: a dry run.
        let o = parse(&args("--build b --schedule --memory-need -R corpus")).unwrap();
        assert!(o.memory_need && o.dry_run);
        assert!(parse(&args("--step-on-node --log x")).is_err());
        assert!(parse(&args("--step-on-node -- true")).is_err());
        assert!(parse(&args("--step-on-node --node-memory 0 --log x -- true")).is_err());
    }

    #[test]
    fn the_node_only_wait_parses() {
        // The corpus step's tests spread over the nodes (mitcad#4802).
        assert_eq!(
            parse(&args("--build b --schedule")).unwrap().node_only,
            None
        );
        let o = parse(&args(
            "--build b --schedule --queue --node-only 300 -R corpus",
        ))
        .unwrap();
        assert_eq!(o.node_only, Some(300));
        assert!(o.queue);
        assert!(parse(&args("--build b --schedule --node-only soon")).is_err());
    }

    #[test]
    fn the_tests_built_beside_parse() {
        // check-all's crates' test builds started with the build step
        // (mitcad#2886): repeatable, none by default.
        assert!(
            parse(&args("--build b --schedule"))
                .unwrap()
                .built_beside
                .is_empty()
        );
        let o = parse(&args(
            "--build b --schedule --built-beside core.cargo_build --built-beside core.cargo_build_release",
        ))
        .unwrap();
        assert_eq!(
            o.built_beside,
            args("core.cargo_build core.cargo_build_release")
        );
        assert!(parse(&args("--build b --built-beside")).is_err());
    }

    #[test]
    fn the_nodes_kept_out_parse() {
        // The check script's UI tests' nodes beside the ctest step
        // (mitcad#2886): repeatable, none by default.
        assert!(
            parse(&args("--build b --schedule"))
                .unwrap()
                .no_nodes
                .is_empty()
        );
        let o = parse(&args(
            "--build b --schedule --no-node 10.0.0.1 --no-node node-c",
        ))
        .unwrap();
        assert_eq!(o.no_nodes, args("10.0.0.1 node-c"));
        assert!(parse(&args("--build b --no-node")).is_err());
    }

    #[test]
    fn the_queues_options_parse() {
        // The service and its questions need no build tree (mitcad#2906).
        assert!(parse(&args("--serve --queue-socket q.sock")).unwrap().serve);
        assert!(parse(&args("--queue-ping")).unwrap().queue_ping);
        // Installing the runner as the queue's program (mitcad#4054).
        let o = parse(&args("--queue-install")).unwrap();
        assert!(o.queue_install && o.queue_program.is_none());
        let o = parse(&args("--queue-install --queue-program bin/queue")).unwrap();
        assert_eq!(o.queue_program, Some(PathBuf::from("bin/queue")));
        assert!(parse(&args("--queue-install --queue-program")).is_err());
        let o = parse(&args(
            "--queue-ui ui.tsv --queue-host 10.0.0.1 --queue-host 10.0.0.2 --queue-check c --queue-since 100 --queue-pid 7",
        ))
        .unwrap();
        assert_eq!(o.queue_ui, Some(PathBuf::from("ui.tsv")));
        assert_eq!(o.queue_hosts, args("10.0.0.1 10.0.0.2"));
        assert_eq!(o.queue_check.as_deref(), Some("c"));
        assert_eq!((o.queue_since, o.queue_pid), (Some(100), Some(7)));
        let o = parse(&args(
            "--build b --schedule --queue --cargo-messages m1 --cargo-messages m2",
        ))
        .unwrap();
        assert!(o.queue && !o.no_queue);
        assert_eq!(
            o.cargo_messages,
            vec![PathBuf::from("m1"), PathBuf::from("m2")]
        );
        assert!(parse(&args("--build b --no-queue")).unwrap().no_queue);
        assert!(parse(&args("--queue-since soon")).is_err());
        // The build step beside the run (mitcad#2964): none by default.
        assert_eq!(
            parse(&args("--build b --schedule")).unwrap().build_gate,
            None
        );
        let o = parse(&args(
            "--build b --schedule --queue --build-gate check-logs/build.phase",
        ))
        .unwrap();
        assert_eq!(o.build_gate, Some(PathBuf::from("check-logs/build.phase")));
        assert!(parse(&args("--build b --build-gate")).is_err());
        // The state of the build beside the run (mitcad#3025): none by
        // default.
        assert_eq!(
            parse(&args("--build b --schedule"))
                .unwrap()
                .built_beside_phase,
            None
        );
        let o = parse(&args(
            "--build b --schedule --built-beside core.cargo_build --built-beside-phase check-logs/cargo-tests.phase",
        ))
        .unwrap();
        assert_eq!(
            o.built_beside_phase,
            Some(PathBuf::from("check-logs/cargo-tests.phase"))
        );
        assert!(parse(&args("--build b --built-beside-phase")).is_err());
        // A run still needs its build tree.
        assert!(parse(&args("--schedule --queue")).is_err());
    }
}
