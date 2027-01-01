# mitcad-testrun

The test runner over ctest (mitcad#790). It runs a build tree's ctests,
each as its own `ctest --test-dir <build> -R ^name$ -FA .*`, so that the
tests' commands, environments, timeouts and labels stay as ctest defines
them, and:

- measures every test of every run: wall time, CPU time (user and system)
  of the whole process tree, hence the mean busy cores, peak memory, and
  the kind of result (passed, skipped, failed, timeout, killed for memory,
  environment, not run);
- keeps the machine's profiles between runs: the last 5 runs of each test,
  its failure score (+10 for a failure, +2 for an environment failure, -1
  for a pass, never below 0) and whether it is timing-sensitive (it failed
  under a load of 70 % or more and passed when it ran again at once on a
  calm host; 10 passes or more clear the mark; a corpus test is never
  marked, mitcad#5631; [the rules](#the-timing-sensitive-mark-mitcad7480));
- learns from the same runs how many UI entries the machine runs at once
  without one disturbing another ([below](#ui-entries-at-once));
- either runs the tests at a fixed parallelism and only records
  (`--measure`, the default), or schedules them (`--schedule`).

It is built with the project, beside the build's other programs:
`build\dev\mitcad-testrun.exe` on Windows, `build/dev/core/mitcad-testrun`
on Linux and macOS (a member of the core workspace). Its scheduling,
profiles and parsers are tested by the ctest `tools.testrun`.

## Use

On Linux and macOS:

```sh
# Measuring at the parallelism of today's runs (records only):
build/dev/core/mitcad-testrun --build build/dev --measure -j 3

# Scheduling by memory and CPU:
build/dev/core/mitcad-testrun --build build/dev --schedule

# On bare metal, by the memory the machine has free (less a reserve):
build/dev/core/mitcad-testrun --build build/dev --schedule --memory-budget free --memory-reserve 6G

# What would run, in which order, with what predictions (runs nothing):
build/dev/core/mitcad-testrun --build build/dev --schedule --dry-run

# A selection, as ctest takes it:
build/dev/core/mitcad-testrun --build build/dev --measure -R '^core\.' -E corpus

# The tests a file names, one exact name a line (any number of them):
build/dev/core/mitcad-testrun --build build/dev --schedule --tests-from run.txt -E corpus
```

`--tests-from FILE` keeps the tests of ctest's listing (with the other
selection arguments) that the file names, and adds the tests that set up
or clean up the fixtures they require, as ctest adds them to a `-R`
selection. It is how `tools/check-all.sh` passes its plan (mitcad#2579):
one `-R` expression of every name grows past what ctest's regular
expressions take (about 1400 names gave `Expression too big` and an empty
listing). A list that names no test, or none of the build tree's tests, or
only tests that cannot run here, is an error (exit 2), never an empty run
that passes; names the listing does not have are printed and left out.

`--exclude-from-file FILE` leaves the tests the file names, one exact name
a line, out of the selection, any number of them, where one `-E`
expression has the same bound as `-R`. It works as ctest's option of this
name (CMake 3.29), which the runner does not need: a setup or cleanup test
of a fixture that a selected test requires runs, whether the file names it
or not, and names the listing does not have say nothing.
`tools/check-all.sh` leaves the dropped tests out this way
([docs/development.md](../../docs/development.md), "Dropped tests").

The tests labelled `extra-slow` (mitcad#5264; one `LABELS extra-slow` in
a test's `set_tests_properties`) run only on request: every run leaves
them out of its selection, a list's too, and prints one line, `testrun:
left out: extra-slow <names> (run on request: --extra-slow or
--only-extra-slow)`; they are not results of the run, so no report counts
them as not run or failed. `--extra-slow` runs them with the others,
`--only-extra-slow` only them (with the setup and cleanup tests of the
fixtures they require; a selection without one runs nothing and says
so). A `--tests-from` list whose every test is left out this way is an
error (exit 2). `tools/check-all.sh --extra-slow` and `--only-extra-slow`
pass the option through.

The tests labelled `node-only` (mitcad#5268; one `LABELS node-only`)
run only on a cluster node in a run with nodes, never on the machine of
the runs, but one that no node could take, which runs there with one line
saying so; a run without nodes runs them as any other test
([Tests labelled node-only](#tests-labelled-node-only-mitcad5268)).
The tests labelled `here-only` run only on the machine of the run
([Tests labelled here-only](#tests-labelled-here-only-mitcad5694)).

On Windows (the VM), from a shell where `ctest` is on `PATH` (or with
`--ctest <path to ctest.exe>`); the UI ctests need the build configured
with `MITCAD_MESA_DIR` as before:

```bat
tools\dev-env\msvc.cmd build\dev\mitcad-testrun.exe --build build\dev --schedule
```

`--help` lists every option. The run writes into `<build>/testrun`
(`--out`): `logs/<test>.log` (ctest's output of each test),
`status.txt` (a line per failure as it happens: kind, test, `priority
lane`, log, note; then `finished`), `report.txt` (the end report),
`results.tsv` (a row per test: result, start, wall, CPU, peak, limit,
prediction, the cores it booked, lane; with [cluster nodes](#cluster-nodes)
the host) and
`failures.tsv` (below). The exit status is 0 when every test passed or was
skipped, 1 otherwise, 2 for a usage or listing error.

### Each test's whole output

A test's log holds every line the test wrote, passed or failed
(mitcad#2614). The runner runs each ctest with `-V`: ctest prints each
line of the test's stdout and stderr as it comes, `<index>: <line>`, in
the order the test wrote them (both go into one pipe; a test that
buffers its stdout, as C's `printf` does into a pipe, writes those lines
when it flushes them). Before the output come ctest's lines on the test's
command, working folder, environment and timeout; after it ctest's result
line. Not `--output-on-failure`: ctest prints a failed test's output there
only after the test, from the copy it kept, and it keeps at most 300 KiB
of it (`CTEST_CUSTOM_MAXIMUM_FAILED_TEST_OUTPUT_SIZE`), so a long output
lost its lines past that.

The runner reads a log lossily (mitcad#6023): a test's output need not be
UTF-8 (on Windows it is in the console code page, where `…` or `ß` is one
byte), and a byte that is not UTF-8 reads as a replacement character, so
the result line and the failure lines are still found. Only a log with no
result line at all reads as one ctest did not run (`no result line from
ctest`).

For each test that did not pass, the runner quotes the lines of its log
that name its failures (`check failed`, `FAIL`, `has no translation`,
`untranslated`, `expected` with `got`, `panicked at`, a speed check's
`over its limit of`; each line once, at most 10, each cut
to 300 characters, a last line counting the rest; past 10 the lines that
name the failing unit, `check failed`, `--- FAILED`, `panicked at` and
`TestDriver: FAIL`, are kept first, so that a test of many units such as
`app.unit` keeps its failing one, mitcad#4881; after them, not counted,
`the screen at the failure: <file>` for each picture that a UI test on
macOS or Windows names, mitcad#5743): under the test's
failure in the progress output and in `report.txt` (`| <line>`), and in
`failures.tsv` (a row per line: test, result, line). `tools/check-all.sh`
prints them after its list of failed tests, a line each:
`ctest <test> (Failed): <line>`. In the log of a failed build of the
crates' tests (`core.cargo_build`, `core.cargo_build_release`) the quoted
lines are the build's errors instead (mitcad#6579), each form where rustc,
cargo and the linkers write it, at the start of a line or of rustc's note
(mitcad#6882: "0 errors", the word in a sentence or in quoted source text
is none): rustc's and cargo's `error: …` and `error[E…]: …`, each behind
the place rustc names on the next line (`<file>:<line>:<column>: error…`),
`error: linking with …` and the linker's own reason (`LINK : fatal error
LNK…`, `<file> : error LNK…`, `rust-lld: error: …`, `collect2: fatal
error: …`), a C compiler's (`<file>(<line>): fatal error C…`), running out
of memory or of paging file (`memory allocation of … bytes failed`, `LLVM
ERROR: out of memory`, a line that ends in `(os error 1455)` or `(os error
12)`), a compiler that crashed, with its exit code, and how cargo ended
(`cargo build --tests failed (…)`). Past 10 the first error with its place
and the first crate that could not be compiled are kept before all others,
then the other crates and the linker's reasons. A test that did not run
because its fixture's setup failed names that setup (`its fixture's setup
core.cargo_build failed`) and quotes no lines: the error is under the
setup. The ctest `tools.testrun` runs the runner
on a build tree of its own (`tests/runs/kept_log.rs`): a test that writes
more than 300 KiB to stdout with lines on stderr among them and fails,
whose every line must reach its log and whose stderr lines are quoted.

A test that passed or skipped itself has one line in the progress output,
and its log stays on the machine that ran it. A test that measures
something, whose figures fail nothing, starts the lines a person must read
with `finding: ` (mitcad#7594): the runner prints them under the test's
line (`| finding: …`, the first 10, each cut to 300 characters), so the
output of a run on another machine has them. They are in no table and not
in `report.txt`. The Windows ctest `core.commit_past_limit_windows` gives
its figures so.

## Measuring per platform

- **Windows:** each ctest starts suspended, goes into a Job Object of its
  own and then runs; every process it starts stays in the job (ctest's own
  job for its test nests in it). The job gives the tree's total CPU time
  and peak committed memory (`PeakJobMemoryUsed`), holds the hard memory
  limit (`JOB_OBJECT_LIMIT_JOB_MEMORY`, reported through a completion
  port), and kills what is left of the tree when the test ends.
- **Linux:** each ctest runs in a systemd scope of its own (`systemd-run
  --user --scope`, cgroup v2) when the user's systemd is there
  (`--no-cgroup` turns it off): the scope's working set
  (`memory.current` less the page cache, `memory.stat`'s `active_file`
  and `inactive_file`) is sampled while the test runs and its largest is
  the peak, its `memory.events` OOM kills mark a test killed for memory,
  and `MemoryMax` is the hard limit. Not `memory.peak`: it counts the
  cache of every file the test wrote or read, which the kernel reclaims
  under the limit (a fresh cargo test build showed a 16 GiB peak). The CPU time comes from `wait4`'s rusage of ctest and the
  children it waited for, or the scope's `cpu.stat` `usage_usec`
  (sampled while the test runs) where that is more: a test ended at its
  timeout leaves its children unreaped, and rusage then counted only
  ctest's own (mitcad#4837: the `f3d.corpus_designs` parts that timed out
  were measured at 0.7 s of CPU in 189 s, predicted at 0.05 cores and
  placed beside more tests on a node). Without a scope the peak is the
  largest single process's (`ru_maxrss`).
  The scopes go into the slice of the user's systemd that the runner
  itself runs in (`--slice=`, the last `*.slice` below
  `user@<uid>.service` in `/proc/self/cgroup`), not into the user's
  default slice: a runner started in a job slice with a memory ceiling, or
  in the slice of its own that `tools/check-all.sh` makes for each run,
  keeps its tests under that ceiling. The memory the budget is a share of
  is the lowest limit (`memory.max`, or `memory.high` where lower) on the
  runner's cgroup path, from its own scope up, or the machine's memory;
  the memory available to a test is the machine's `MemAvailable`, or less
  where a cgroup on that path is nearer its limit (its limit less its
  working set: `memory.current` less the page cache of `memory.stat`), so
  that other jobs in a shared slice count too.
- **macOS:** `libproc` samples the sum of resident memory of the test's
  process group and descendants. PID plus process start time identifies
  ownership, including observed detached/orphaned children; PID reuse
  cannot transfer it. Live memory greater than the prediction reserves
  that larger amount before another test starts. An unreadable sample
  keeps the prediction reserved. Shared pages may be counted more than
  once and short-lived children can end between samples: this is sampled
  accounting, **not a kernel hard limit**. `wait4` supplies CPU time and
  a largest-process peak fallback for such short processes. System load
  comes from the host's CPU ticks. Available memory is read with
  `host_statistics64`: free plus inactive pages under normal memory
  pressure, only free pages under warning pressure, zero under critical
  pressure. Speculative and purgeable pages are not added again. Without
  a pressure reading only free pages count; a failed VM reading gives no
  additional headroom. This is a conservative estimate, not a whole-tree
  memory measurement. The report separately records the admission budget
  and the sampled memory of the running tests; neither is system-wide
  memory in use. No hard memory limits.

The system load for the CPU gate: `GetSystemTimes` (Windows), `/proc/stat`
(Linux), `host_statistics` (macOS), sampled every 0.5 s.

`tools/test-macos.sh` uses
`--schedule --memory-budget free --corpus-children`. The runner's
history-based ceiling (half the cores until enough tests have profiles,
then the cores) replaces a fixed test count. The available-memory reserve
defaults to the larger of 4 GiB and a tenth of physical memory; explicit
runner options override these defaults. Aqua tests still share
`macos_desktop` and the cross-checkout GUI lock, with at most one
timing-sensitive UI test below 70% CPU load. Five audited workflows in
each frontend instead own Aqua only for each `ui_run_app` lifetime: at
most two harnesses may prepare isolated fixtures or verify files beside
each other. Actual apps still never overlap. These labels do not make
AppKit, native input, screenshots or Metal headless. Set
`MITCAD_MACOS_PARALLEL_HARNESSES=OFF` at configure time to keep the entire
harness under its original CTest desktop lock.

Qt component workflows labelled `macos_headless` run on the offscreen
platform without viewport rendering or an OpenGL context. Their processes have
private settings, files and virtual screens. They use normal memory/CPU
admission rather than the UI cap or sensitive lane, including when an old
profile records desktop contention. Their assertions and test commands
remain the same with `MITCAD_MACOS_HEADLESS_TESTS=OFF`, which restores the
normal GUI for comparison. Actual Aqua input and viewport acceptance stay
in the desktop lane.

Cargo build fixtures keep a common `cargo_build` lock, their fixture
dependencies, a minimum 6 GiB prediction and at most two compiler jobs
(one when current free headroom requires it, or the caller requests one).
They may overlap unrelated tests. `MITCAD_CARGO_MAX_JOBS=2` also caps
direct CTest execution. Timed Metal checks still run alone. The wrapper gives no UI
learning bound, so its contention-rerun mode is not enabled. `--measure`
still defaults to one test and an 85% budget.

## The profile file

Per machine (cores and memory differ), outside every build tree and
mirror so that fresh build folders and removed mirrors keep it:
`MITCAD_TEST_PROFILES`, else `~/.mitcad/test-profiles.json`
(`%USERPROFILE%\.mitcad\test-profiles.json` on Windows), or `--profiles`.
Runs of several checkouts on the machine add to it one at a time (a lock
file beside it); `--no-record` leaves it alone.

```json
{
  "format": 1,
  "machine": { "cores": 16, "memory": 34359738368 },
  "tests": {
    "core.model": {
      "runs": [
        { "when": 1793000000, "result": "passed", "wall": 41.2, "cpu": 160.3,
          "peak": 2147483648, "load": 0.62, "limit": 8589934592 }
      ],
      "failure_score": 0.0,
      "sensitive": false,
      "memory_kills": 0
    },
    "app.ui-windows-pick": {
      "runs": [
        { "when": 1793000100, "result": "failed", "wall": 31.0, "cpu": 20.1,
          "peak": 402653184, "load": 0.55, "limit": 4294967296, "beside": 3 },
        { "when": 1793000900, "result": "passed", "wall": 28.4, "cpu": 19.0,
          "peak": 398458880, "load": 0.21, "limit": 4294967296, "beside": 0 }
      ],
      "failure_score": 1.0,
      "sensitive": false,
      "memory_kills": 0,
      "ui_room": 1
    }
  }
}
```

`beside` (a UI entry's runs only), `child_seconds` (a corpus test's runs
only, [its children's cores](#a-parts-runs-of-two-deals)), `ui_room` and
`room_passes`, and the timing-sensitive mark's `rerun_of` (of a run), `mark_passes` and
`load_failures` ([its rules](#the-timing-sensitive-mark-mitcad7480)), a run's
`waited` ([its wait for a processor](#a-time-limit-under-load-w-133)) and the short runs
(`short`, `past` and `since`, below) are left
out where they are not set (an older file's `ui_caps` is not read, and
its next save drops it)
([UI entries at once](#ui-entries-at-once)). A corpus test keeps its
files' last runs too, `"files": { "<key>": { "wall": 41.3, "peak":
805306368, "when": 1793000000 } }` ([below](#corpus-tests)), left out
for the other tests.

A run that did not do the test's work replaces none that did
(`profile::keep`). `geometry.draw_shared.a` is skipped in a build without
DRAWEXE (1.2 s, else 69 s), and `cli.simulation_loudspeaker_long` took the
results its solver had kept in the build folder (2 to 4 s, else 91 s). Five
such runs pushed the real ones out, and the longest tests were planned as the
shortest. The runner knows them by their times, whatever the reason: a run is
short when a kept run that passed, of 10 s or more, took over five times its
wall time and over five times its CPU time. The short runs since the last real one
are held apart in `short`, with the fields of `runs`, and predict nothing
(neither time and cores nor memory and its limit). A real run drops them, and
also the short ones in `runs` from before the first real run. Ten short runs
in a row are the test's new length: they become its `runs` (the last five),
so a test that has really become over five times faster is predicted by its
new time from its tenth such run on. A smaller gain counts at once.

The five runs before the last five stay in `past`, with the fields of `runs`
(left out while there are none). They predict nothing either: they are for
reading two profile files as one (`--profiles-also`,
[the corpus run on a node](#a-checks-heavy-steps-on-nodes)). The last five
alone do not tell whether a test has become faster or has only taken earlier
results since its file began. Whenever `past` and `runs` hold ten runs
together, `since` is set to the start of the first of them: from then on the
file knows the test's length. It stays when a real run then drops the short
ones among the ten, so that fewer are left.

The prediction of a test is the 90th percentile of its last runs' wall
time, busy cores and peak memory, the memory times `--margin` (1.25).
The wall time and the cores are read from the runs at a low load only
(mitcad#4946, `profile::calm_runs`): each run keeps its host's mean load
(`load`), and a run counts for them when its load is at most 0.5 or
within 0.15 of the calmest kept run's (all of them count when they had
about the same load); the memory is read from every run. A run on a full
host is not the test's length: `cli.f3d_edit_reported` ran 116 to 137 s
alone, 356 s once on a full host, and that run in the 90th percentile made
it a long entry (`schedule::LONG_WALL`), which starts among the first at
the compile gate, when the nodes fill up, so it ran slowly again and kept
its prediction.

Before that, the runs that waited for something outside the test are left
out of the wall time and the cores (mitcad#7547, `profile::unheld_runs`): a
run at least half longer than another kept run whose CPU time rose by less
than half as much. While the shared file server stalls, tests wait on every
node and the nodes look calm, so by its load alone such a run counted before
all others: `cli.gears_crown` (7 s, 3.7 cores busy) took 24 s with one core
busy at a load of 0.15, and the next check booked it one core on its host.
When half of the kept runs or more waited, all count, so a test that waits
longer by itself is predicted by its new time after at most three runs. A
test with no history:

- borrows the median prediction of its siblings that have one: the tests
  that require one of its fixtures or carry one of its labels (the crates'
  tests share `cargo_tests_debug`, for example);
- else is guessed by its kind: UI tests (`app.ui-*`, or labelled `ui`)
  1 GiB and 1 core, corpus tests (`corpus` in the name or a label) 2 GiB
  and 2 cores, the others 512 MiB and 1 core (`--default-memory`,
  `--default-cores`), all 60 s (`--default-wall`); ctest's `PROCESSORS`
  raises the cores. The cargo test builds run one at a time (RESOURCE_LOCK
  `cargo_build` on Linux and Windows, RUN_SERIAL on macOS).

A test that needs more memory than its guess says so in its ctest
`ENVIRONMENT`: `MITCAD_TEST_PEAK=3600M`, its peak as a size
(`profile::declared_peak`, mitcad#6052). Without a history it is predicted
at no less than that, and its hard limit ("Safety" [below](#scheduling---schedule))
counts the declared peak in place of a smaller guess. It is for a test
that peaks near 4 GiB or above, and for a new part split off such a test:
one peaked at 3.4 GiB like the test it was split off, whose history gave
that one a limit of 6.9 GiB; under the new name's 4 GiB the import cut an
item short.

It stays a test with no history until its own first run, which replaces
the guess. While fewer than half of the tests have a history, at most half
the cores' worth of tests run at once (as `ctest -j <cores / 2>`), so a
first run is not slower than ctest at that; with most tests known the cap
is the cores. `-j` sets the cap.

## Scheduling (`--schedule`)

Whenever a test ends, and every 0.5 s:

1. **Memory is the hard limit:** the running tests' predicted peaks plus
   the candidate's stay within the budget, and the memory available to
   the tests (read again at each decision; on Linux the cgroup headroom
   above, see "Measuring per platform") stays above `--memory-floor`
   (1.5 GiB). With nothing running any test starts, so that one larger
   than the budget still runs, alone. The budget (`--memory-budget`) is
   85 % of a basis: `MITCAD_TEST_MEMORY` when set, else the larger of the
   physical memory (on Linux the lowest cgroup limit above the runner
   where lower) and, on Windows, the commit limit (physical memory plus
   the paging file); the basis is read again during the run and only
   grows. An absolute `--memory-budget 24G` is used as given.
   **A VM with Hyper-V dynamic memory** reports only its current
   assignment as physical memory (6 or 18 GiB on different runs of the
   same VM): give it `--memory-budget` as a size (e.g. `24G`) or set
   `MITCAD_TEST_MEMORY` to its maximum memory.
   **On bare metal**, `--memory-budget free` (mitcad#872;
   `tools/check-all.sh` gives it there, not in a VM) is a budget from the
   free memory: at each decision it is the running tests' predicted
   memory plus the memory available less a reserve (`--memory-reserve`,
   default the larger of 4G and a tenth of the basis) less what the
   running tests are still predicted to grow into (each one's prediction
   less its scope's working set now: a test just started has not yet
   taken its memory, which the available memory does not show), at most
   85 % of the basis (`schedule::free_budget`). So a candidate starts only
   while the memory available exceeds the reserve by its prediction and
   that growth: when another job (an agent's build) takes memory, fewer
   tests start, and more when it ends. The corpus tests get the reserve
   as `MITCAD_CORPUS_RESERVE` for their children ([below](#corpus-tests)).
   The run's first lines and the end report give it (`Memory budget from
   the free memory: ...`, at the start and its range over the run); the
   report's `budget` is its cap.
2. **CPU is the soft limit:** no test starts at or above `--cpu-gate`
   (0.9) of the load; the load is the measured one or the running tests'
   predicted cores where higher (a test just started has not yet loaded
   the processors). `-j` caps the tests at once (default: the cores, or
   half of them while fewer than half of the tests have a history).
   **CPU booking** (mitcad#4803, `schedule::books_cpu`): a test books its
   own predicted cores (the p90 of its runs' CPU time over wall time) as it
   books its memory: it starts only while that load plus its own share of
   the host's cores stays within the gate, so a test of several cores does
   not start beside a nearly full host just because the load is a little
   below the gate (`cli.taper_many_edges_reported` and `ui-rvt-import` ran
   220 to 1220 s in bundle checks by what ran beside them). A test books at
   most the gate's share of the host's cores, so one predicted larger than
   the host still starts once no other test of the run is there; a host
   with none of the run's tests books nothing (the gate alone holds), so
   another job's load below the gate never keeps a test from an idle node
   for good. The same rule holds on the cluster's nodes and in the test
   queue, for every client. The check script's UI tests book their
   measured cores too (`queue::ui_cores`, from the CPU time `--record-ui`
   keeps, [below](#ui-entries-at-once)); one core while a UI test has no
   measured run. A planned corpus test books its children's measured
   cores (mitcad#4839, `corpus::child_cores`, [below](#corpus-tests)),
   not one core a child. `results.tsv`'s `predicted_cores` (mitcad#4883)
   is what each test booked, beside `cpu_s / wall_s`, what it kept busy,
   and `host` where: a test that goes past its booking, and what ran on a
   host at once, read from the table alone. The UI entries' bookings are
   their p90s from `--record-ui`'s runs (`queue::ui_cores`), their CPU
   time in `ui-runs.tsv`. While a long entry runs on a host, and for a
   long entry itself, the gate and the tests at once count the host's
   whole cores instead of its threads (mitcad#4906, `schedule::whole_cores`,
   [Cluster nodes](#cluster-nodes)), so the long entry keeps a core of its
   own.
3. **Longest first:** each test's rank is its predicted wall time plus the
   longest chain of tests waiting for it (DEPENDS, fixtures).
   **The first claim on memory** (mitcad#2177, `schedule::claimant`): of
   the ready tests that may start now or that only memory keeps waiting
   (the budget, not a lock, the CPU gate or a test that runs alone), the
   one ranked highest holds every test ranked below it to what leaves it
   room: such a test starts only where its prediction and the claimant's
   fit the budget beside the running tests (`schedule::leaves_room`). A
   test of the priority lane passes the claim of a test outside it, but
   not the claim of a long entry (below; mitcad#4038: at a big check's
   compile gate some twenty lane tests started on the machine of the run
   past the claim of the check's longest entry, which then waited minutes
   for memory and ended the run). A
   claimant larger than the budget can ever be (its cap) claims nothing
   and waits for an empty machine as before. So the test at the head of
   the longest chain, the cargo test build that the Rust tests wait for,
   starts as soon as the memory comes free, rather than waiting while
   smaller tests take that memory again and again (in bundle checks it
   waited 9 to 12 minutes and then ran nearly alone for 14 to 20 at the
   end of the ctest step). The report names each claim that held tests
   back (`First claim on memory (the tests ranked below left it room):
   core.cargo_build from 0:05, started 0:40 (25.9 GiB predicted)`).
   **Built beside** (`--built-beside NAME`, mitcad#2886): the check
   script starts the crates' test build with its build step, the same
   ctest (`core.cargo_build`, `core.cargo_build_release`) in the
   background, and names it here. Such a test is predicted light (256 MiB,
   0.1 cores, `profile::built_beside`) with its wall time kept, so it
   keeps its rank and finds the build done, without claiming the memory
   the build beside already takes (the free budget counts that as used).
   With `--built-beside-phase FILE` (the check script's
   `check-logs/cargo-tests.phase`, mitcad#3025) it does not start while
   the file's first word is `planning` or `running` (`gate::beside_read`;
   any other word, an empty file or none lets it start): bundle-dev-255's
   check started it while the build beside still ran, the two builds took
   13.2 and 9.3 GB at once beside the C++ build, and the machine's
   memory-pressure killer stopped the check. The crates' tests whose
   binaries the build beside has linked start meanwhile
   (`--cargo-messages`), the wait in a cycle is not reported while it
   holds, and the run says when it lets go (`the crates' test build
   beside the run has ended at …; core.cargo_build may start`). After a
   failed build beside, or one whose group was killed (the file still says
   it builds, but the process its second word names is gone), it is not
   built again in the same run (2.12.2026, one owner per build: rebuilds
   after a kill were killed again under the same memory pressure): it is
   not run, and says why; the tests of the crates it linked run
   ([below](#the-crates-tests-by-crate)). Its run is not recorded in its
   profile: the profile keeps the runs that did the build, for the runs
   without it. Tested in `gate.rs` (the states) and
   `tests/runs/built_beside.rs` (a build tree whose build beside ends
   with `ok`, then with `failed`).
4. **Complementary pairing:** among the tests ranked within 60 % of the
   longest, the one whose memory and cores leave the remaining memory and
   CPU in the most even shares (a memory-heavy CPU-light test when much
   memory and little CPU is left, and the other way round).
5. **The priority lane:** tests with a failure score of at least
   `--lane-score` (1) start first, highest score first; while lane tests
   wait, the others may use only 80 % of the budget (`--lane-share`) and
   one slot less, so the lane runs beside the long tests.
   With `--changed FILE` the tests related to the change join the lane
   too ([below](#tests-related-to-a-change)).
   **Long entries first** (mitcad#3963, mitcad#4038,
   `schedule::long_entry`): a test predicted to run at least 240 s
   (`schedule::LONG_WALL`), in the lane or outside it, starts before
   everything else (the highest rank first; within the lane too, whatever
   the others' failure scores), is not held back by the lane's share of the
   budget or its slot, and the lane leaves it its first claim on memory
   (above). In big bundle checks the lane held 1541 to 1813 of some 2120
   entries, in later ones nearly all of them; a long entry waited behind
   the lane, found the nodes full and ran last, minutes after everything
   else. Everything else keeps the lane's order. 240 s since mitcad#4054
   (300 s before): a big check's ctest tail after the compile gate is nine
   to twelve minutes, the lane takes about three of them to start, and
   `rvt.corpus`, predicted 298.7 s and so not a long entry, ran 262 and
   366 s in bundle-dev-695 and -696.
6. **Timing-sensitive tests** ([what marks
   them](#the-timing-sensitive-mark-mitcad7480)) start only below `--sensitive-load` (0.7),
   at most `--sensitive-max` (2) at once; `--sensitive 'app.ui-*'` marks
   tests sensitive from the start. With a bound for the UI entries
   (`--ui-max` or `MITCAD_UI_JOBS`), **UI entries** start only while fewer
   than that bound run, and only where neither they nor a
   running UI entry would have more UI entries beside them than their room
   ([below](#ui-entries-at-once)); a UI entry that failed beside others
   runs again alone, after the others. Without a bound they start as other
   tests do.
7. **Safety:** each test's hard memory limit is the largest of 4 GiB,
   `--limit-factor` (2) times the p90 of its history's peaks and that
   factor times its kind's guess (or the peak it declares, where that is
   more, `MITCAD_TEST_PEAK`), at most 95 % of the memory. RUN_SERIAL
   tests (they run alone) and tests whose history's largest peak is over
   4 times its smallest (a cold build after warm ones) get no limit. A
   test killed for memory counts as an environment failure (+2), its
   profile keeps the run with the larger of its peak and the limit, and it
   reruns once alone without a limit (the report names the rerun); no test starts
   while the build folder's disk has less than `--disk-floor` (10 GiB)
   free, and the tests left are reported as not run for that reason.

Both modes keep exactly the properties ctest reports, nothing more:
DEPENDS and a fixture's setup tests order only the tests that name them,
a test whose fixture setup failed is not run, cleanups run after every
test of their fixture, a RESOURCE_LOCK keeps apart only the tests with the
same lock, and only a test with RUN_SERIAL set runs alone (as with ctest
-j, nothing else runs beside it). In this tree the cargo test builds,
`core.cargo_build` and `core.cargo_build_release`, share the lock
`cargo_build` on Linux and Windows and have RUN_SERIAL on macOS
(`core/CMakeLists.txt`); the Windows UI tests that use the system
clipboard, which all tests of one ssh logon share, hold the lock
`system_clipboard` (mitcad#870). macOS Aqua UI and render-surface tests
share `macos_desktop`, so they exclude each other while independent model,
geometry and offscreen unit tests may run beside them. The shell UI
harness also holds a per-user file lock across separate runs and checkouts.
RUN_SERIAL remains for the timed `cli.perf_*`, the macOS Cargo builds and
Metal scene acceptance, and the Metal surface tests whose parallel
execution has not been validated. A macOS Cargo build needs this isolation because
its memory profile records the largest child process rather than the
whole compiler process tree, and no hard memory limit is available.
`--dry-run` shows
each test's RUN_SERIAL and RESOURCE_LOCK. A test still running two minutes after its ctest TIMEOUT
(1500 s by default) is stopped and counted as a timeout.

On a slower machine (`MITCAD_TEST_TIME_SCALE`, mitcad#2683;
[docs/development.md](../../docs/development.md#a-slower-machine)) the
timeouts are those times the factor: the build multiplies them when it is
configured (`cmake/TestTimeScale.cmake`; ctest takes no factor of its own)
and writes the factor to `<build>/test-time-scale.txt`. The runner reads
that and its own run's variable (`src/time_scale.rs`): the head of its
output and of `--dry-run` names the factor when it is not 1 (`Time scale 3
(MITCAD_TEST_TIME_SCALE): ...`), and says when the build was configured
with another factor than the run's, whose timeouts are then not the run's.
A test without a TIMEOUT has the default times the build's factor. The
ctest `tools.testrun` configures a project of its own with and without the
factor (`tests/runs/time_scale.rs`).

Every failure is printed as it happens (marked `priority lane` for the
lane's tests) and appended to `status.txt`, so that a fixer can start
while the run goes on. The end report gives the total time; the means over
the run of the system's CPU load and memory in use (sampled every 0.5 s,
weighted by time), of the tests' busy cores, of the tests running at once
and of their predicted memory (the sums of each test's CPU time, wall
time and predicted memory times wall time, over the run's wall time); the
critical path, the chain of tests that ended the run, each with what held
it back (its dependency, a test that runs alone, a resource lock, or memory
and CPU that came free) and how long it waited; the longest tests, the
failures by kind and the tests whose profile changed much (wall time or
peak halved or doubled). In `results.tsv` the `lane` column is 1 for a
test that ran in the priority lane.

## UI entries at once

How many UI entries a machine runs at once without one disturbing another
(roadmap step 5: the Windows VM's session 0, Linux's Xvfb displays,
macOS) is learnt from the ordinary runs, not from a measuring run of its
own (`src/concurrency.rs`). A UI entry is a test of the UI kind
(`app.ui-*`, or labelled `ui`), or a UI test `tools/check-all.sh` runs
itself and hands over (`--record-ui`, below).

- **What each run records:** a UI entry's run keeps `beside`, the most
  other UI entries that ran beside it. In `--schedule` with a bound (see
  below), a UI entry that failed or timed out with others beside it runs
  once more alone, after the others (check-all's own UI step reruns its
  failures after the others too, up to `--ui-retry-jobs` at once, each
  with fewer beside it than its failure had, mitcad#657, mitcad#2177);
  its result counts, the first attempt is named in the
  report (`Rerun alone (failed beside other UI entries)`), in
  `status.txt` (`ui`) and in its note.
- **A contention failure:** a UI entry failed beside `b` others and then
  passed with fewer beside it (alone). It adds +2 to the failure score,
  as other failures of the environment, not +10.
- **A test's room** (`ui_room` in its profile): the other UI entries it
  may have beside it. A contention failure beside `b` halves it to `b / 2`
  (0: no other UI entry beside it); 3 passes with the room full (at least
  that many beside it) grow it by one. `--dry-run` shows it (`UI room N`).
- **The machine's cap:** UI entries at once. It is the bound, `--ui-max`,
  else `MITCAD_UI_JOBS`, one value for the scheduler, `--ui-cap` and the
  end report; without either there is no cap. The scheduler admits a UI
  entry, as any test, only while its predicted memory fits the budget
  beside the tests running. Contention failures never lower it, however many UI
  entries fail so in one run: each lowers only its own test's room
  (mitcad#872, mitcad#2124; the earlier rule dropped the cap by one after
  a run with two or more of them and grew it back only after two clean
  runs at it, so a few tests sensitive to load held a 12-core 30 GB VM
  with `MITCAD_UI_JOBS=6` at 2 for good). A profile file in which an older
  runner learnt a lower cap (`ui_caps`) needs no hand edit: that field is
  not read, and the file's next save drops it. The end report gives the
  run's line (`UI entries at once: cap 6; this run at most 6, 2 failed
  beside others and passed with fewer beside them (their rooms lowered),
  ...`; without a bound `UI entries at once: no cap (memory budget); this
  run at most 15, ...`). Measuring
  mode records and learns the rooms too, but neither reruns nor holds UI
  entries to the cap.

**A machine opts in by giving the bound** (`--ui-max N` or
`MITCAD_UI_JOBS`). Only then does the scheduler start a UI entry only
while the UI entries running are fewer than the cap and its room and every
running UI entry's room allow one more beside them (non-UI tests are not
counted), and rerun a UI entry alone after a failure beside others.
Without a bound the runs still record `beside` and learn the rooms, but
UI entries are held by no count: no cap, no rooms, no rerun; only the
memory budget and the CPU rules admit them, as every test (mitcad#2260:
the Windows VM runs about 15 at once so), and the report says `no cap
(memory budget)`. With a bound, `MITCAD_UI_JOBS` is the number at once, held
lower only by the memory budget and, for a test that failed beside
others, by its room. `--dry-run` and the run's first lines say which
applies.

Owner 22.11.2026: do not change how many UI entries run at once (the
default without a bound, the bound's handling, MITCAD_UI_JOBS) without
the owner's explicit permission; 934331a20 capped the Windows VM at 4
unasked and slowed every Windows round several times over (mitcad#2260).

`tools/check-all.sh` runs the Linux UI tests (`tools/ui-*-test.sh`) itself,
not as ctests. For such a caller:

```sh
# The cap to run at (the bound; MITCAD_UI_JOBS when --ui-max is not given):
build/dev/core/mitcad-testrun --ui-cap --ui-max "$MITCAD_UI_JOBS"
# Each UI entry's learnt room, a line each: name, the most other UI entries
# beside it (check-all starts such a test only while few enough run, and
# no other while it runs with its room full, as the scheduler does):
build/dev/core/mitcad-testrun --ui-rooms
# Its UI runs, a line each in the order they ended (both attempts of a
# test rerun alone): name, exit status, seconds, other UI entries beside it,
# and optionally the host it ran on (local or a node's address; check-all
# writes it for the check history, the runner does not read it), the
# run's CPU time in seconds (empty: not measured) and how long it waited for
# a processor, seconds (empty: not known; W-540). A line with one more
# column refuses the file, so the runs' start times are in the check's own
# ui-starts.tsv.
printf 'ui-pick\t1\t40\t11\t10.77.0.106\t52.1\nui-pick\t0\t38\t0\tlocal\t\n' > ui-runs.tsv
build/dev/core/mitcad-testrun --record-ui ui-runs.tsv --ui-max "$MITCAD_UI_JOBS"
```

`--record-ui` adds the runs to the profiles (exit status 0 passed, 124 and
137 timed out, 77 skipped, others failed), which lowers or grows their
rooms, and prints what the run taught; neither needs `--build`.

The CPU time (mitcad#4803) comes from the check script's `run_ui`: on a
node from `--on-node`, which leaves `<log>.usage` (one line, the CPU
seconds and the peak bytes of the command's process tree on the node and
the seconds it waited for a processor there, emptied when the run starts), and on the machine of the run from bash's
`time` (user and system time of the processes the test waited for). The
`--queue-ui` client books each UI entry's p90 of CPU over wall time from
those runs on its host (`queue::ui_cores`; without the runs' wait for a
processor; runs without a CPU time do not count, one core while there are
none).

## Corpus tests

A corpus test (`corpus` in its name or a `corpus` label) imports its
files in child processes, several at once (`core/tests/parallel_runs.hpp`:
`test_f3d_import`, `test_brep_import`, `test_exchange`, and
`mitcad_run_parallel` for the scripts' corpora, `f3d.corpus_designs`
among them, its imports with a debug build's own-start time, mitcad#847),
mitcad#832. `rvt.corpus` (its project and its link check, keyed by the
content ids they import), `dwg.corpus` (a drawing each) and `3dm.corpus` (a model each, mitcad#1715) do so too
since mitcad#875 (`ifc.corpus`, a file each, since mitcad#4897: its 107
files one after another kept one core busy for 250 to 400 s); they run in
`tools/check-all.sh`'s ctest step, which
gives them `--corpus-children` as the corpus step does its tests:

- **Each file's time and peak.** For every corpus test the runner names
  a table in `MITCAD_CORPUS_RECORD` (`<out>/corpus/<test>.runs.tsv`), to
  which the test appends a line per child: the file's key (its path, or
  the label of a `mitcad_run_parallel` list), seconds, peak bytes and
  `ok` or `failed`, each line as its child ends, also one that ends
  while a child before it in the test's order still runs (mitcad#4837:
  written at the end only, a test that ran into its timeout recorded
  nothing and never got the history that plans its children). The profiles keep each
  file's last run under the test's `files`; a file not run for 60 days
  goes. `--no-record` leaves them alone. A child that the memory gate
  (`MITCAD_CORPUS_RESERVE`) holds back is named in the test's output when
  it starts to wait and when it starts. `f3d.corpus_designs`' parts add
  their designs' rows to the table they give the runner for the designs
  without a time there (each row's `check time:` and `check memory:`,
  else 2 GiB; `tools/cli/f3d-design-rows.cmake`), so that the gate does
  not expect each child at the limit per child.
- **The longest files first.** A test with files in its profile gets
  their times in the table `MITCAD_CORPUS_FILES` names
  (`<out>/corpus/<test>.files.tsv`: key, seconds, peak bytes). Its
  children start by them, the longest first; a file without a time by
  its size at the known files' median seconds per byte, or among the
  first when it has no size.
- **Children from the profile** (`--corpus-children`, which
  `tools/check-all.sh` gives its corpus step unless `--corpus-jobs` is
  given). Each corpus test with files in its profile gets its children at
  once in `MITCAD_CORPUS_JOBS`: every such test starts with two (one with
  a single file), then a child at a time goes to the test that would end
  last (its work, the sum of its files' times, over its children, never
  below its longest file), as long as one more shortens it, all the
  children together within the machine's cores and their predicted
  memory (256 MiB per test and each child its test's largest file's peak
  times `--margin`) within the budget. So a long test gets more children
  and a short one fewer, and they end at about the same time.
  **A child's cores** (mitcad#4839, `corpus::child_cores`): an import
  child runs several threads, so each child counts the cores its test's
  children kept busy, the p90 over the test's runs of its CPU time over
  its files' seconds (at least 1, at most 8). Each run keeps its own
  children's seconds for it (`child_seconds` in the profile,
  `corpus::child_seconds`, mitcad#7462,
  [below](#a-parts-runs-of-two-deals)); while no run has them, the files'
  last times stand in for them. The children share the
  cores by them, a test planned for a node keeps them within the
  smallest node's threads, and the test's predicted cores, which it
  books on its host, are its children times them. Counted as one core
  each, the f3d designs' children (3.5 cores), the dwg corpus's (3.1) and
  the iam and ipt corpora's (1.5 to 1.7) booked a third to two thirds of
  what they took: in the bundle checks of 14.12.2026 four of them filled
  the node of `cli.taper_many_edges_reported` (one core, about 500 s
  alone) with 12 to 14 busy threads of its 20, and it took 575 to 659 s.
  The run's first lines name the cores of such children
  (`f3d.corpus_designs.2 4 (2048M, 3.5 cores each)`). A child's
  memory limit, `MITCAD_CORPUS_MEMORY`, is `--limit-factor` times its
  test's largest peak of a file (a limit on committed memory, which
  exceeds the resident peak), never below the caller's
  `MITCAD_CORPUS_MEMORY` (1536M when unset). The test's own prediction
  and hard memory limit follow its children. The corpus tests without
  files in their profile (their first run, or a test that imports in one
  process) keep the caller's variables, and their predictions are kept
  out of the room the others share. So does a test whose ctest
  `ENVIRONMENT` declares more files (`MITCAD_CORPUS_COUNT=<n>`, the
  `f3d.corpus_designs` parts' designs) than its profile has
  (`corpus::demand_of`, mitcad#4837): a part ended by its timeout
  recorded only the designs that finished, and planned by one design it
  got one child, its other designs one after another. A part that also
  names its designs (`MITCAD_CORPUS_KEYS=<id>,…`, mitcad#4852) is planned
  by exactly those, each by its newest run in any part
  (`corpus::dealt`). The run's first lines name each
  planned test's children; `--dry-run` shows the variables.
- **A test that no longer imports in children** (mitcad#872): a corpus
  test that passes while its children recorded nothing, although its
  profile has files, imports in one process now, and its files go from
  the profile (`corpus::one_process`), so that the next run predicts it
  by its own history. `f3d.corpus_designs` checked its designs one after
  another from 0.32.0 until mitcad#874 put them back on children;
  planned by its files it was predicted at its longest design's 314 s
  with two children's 7 GiB held for it, and took 498 s. A run with
  `MITCAD_CORPUS_JOBS=1` keeps the files (mitcad#7462): told so, the
  corpus scripts import in their own process whatever they do with more.
- **Children wait for memory** (mitcad#872): with the budget from the
  free memory the runner gives each corpus test `MITCAD_CORPUS_RESERVE`
  (the reserve, unless the caller set it); a child beside others then
  starts only while the memory available (`MemAvailable`, or less where
  a cgroup above the test's own is nearer its limit, its working set
  without the page cache) exceeds the reserve by the child's expected
  peak (its file's last, from `MITCAD_CORPUS_FILES`, else the limit per
  child), and the test's own scope (its memory limit less its working
  set) still holds that peak, without the reserve; checked again every
  0.5 s (`parallel_runs.hpp`, `may_start`). The reserve keeps memory for
  the machine and the work beside the test, which the test's own scope
  does not hold (mitcad#4837: on the cluster's nodes the 2 GiB reserve
  was taken from the 4 GiB scope of a part without a history, and its
  second design of 2 GiB waited with 4076 MiB left there, on every node
  alike).

## Tests related to a change

`--changed FILE` (roadmap step 4) names a list of the changed files, a
path a line, relative to the source tree as `git diff --name-only <base>`
prints them (absolute paths in the tree are taken too; empty lines, lines
starting with `#` and paths outside the tree are left out). Each test
related to one of them gets a failure's raised place for this run: 10 is
added to its failure score (to order the lane; the profile keeps its own
score) and, in scheduling mode, it joins the priority lane whatever
`--lane-score` says, so that a change's own tests run and report first.
The run prints the changed files' count and the related tests.

A test's sources, from its ctest registration and the tree
(`src/changed.rs`):

- the files and folders of the source tree its command and its
  `ENVIRONMENT` name (its script, a cli test's JSON, a `cmake -P` script,
  a folder of tests), not those in the build folder;
- the areas each of those files declares in `# check-all sources:
  <path>...` lines, the header lines `tools/check-all.sh` reads for its UI
  tests (the UI ctests' scripts: `tools/ui-*-test.py`,
  `ui-windows-*-test.ps1`, `ui-macos-*-test.sh`, `ui-scripts/*.mitcad-ui`);
- for a crate's tests (`cargo-tests.cmake -- run|parts|build <package>`,
  `cargo test --doc -p <package>`) each package's folder, from the
  workspace's members (`core/Cargo.toml`; no globs);
- for a test program CMake builds (the command's program, e.g.
  `test_geometry_sheet`, `mitcad-cli`) its own target's sources, from CMake's file
  API reply in the build folder (`.cmake/api/v1/reply`, which
  `tools/check-all.sh` asks for; without it this part is left out).

The source and build trees come from the build's `CMakeCache.txt`. A
source covers a changed path that is that file or lies in that folder.
Only these direct sources count, not the crates and libraries they use in
turn, so that a change to a crate or library every test uses does not put
every test in the lane (the fingerprints of `tools/ctest-fingerprints.py`
and, with `--categories`, the test categories of `tools/test-categories.tsv`
decide which tests run at all; this only orders them).

## Release fingerprints

A release gate runs every test on every platform (Linux `tools/check-all.sh
--full`, the Windows and macOS full ctest), although the kernel's geometry
tests, about two fifths of all tests' CPU time, seldom have anything new to
check when `geometry/` and the OCCT port have not changed since the last
release (mitcad#1822). So in a release gate's run (`--release-passed DIR
--release-tag X.Y.Z-rcN`) a `geometry*` ctest is skipped when its
fingerprint is one with which it passed in an earlier release gate of the
same platform. No other test is skipped this way, nor a test that sets up
or cleans up a fixture.

The fingerprint (`src/fingerprint.rs`) is the logic of
`tools/ctest-fingerprints.py` (the development checks' ctests, [the check
script](../../docs/development.md#the-check-script)) in Rust, so that it is
the same on Linux, Windows and macOS: a SHA-256 of what the test depends
on, found from the build itself:

- its registration in ctest's listing (command, properties), without the
  checkout's and the build folder's paths;
- the files and folders of the source tree its command and environment
  name;
- the files and folders it declares it reads (ctest's `REQUIRED_FILES`, for
  a test that reads more than its command names, such as
  `repo.translations` and the catalogues beside its list, mitcad#4815);
- each program it runs or names (the test executable): the CMake targets it
  is built from, through their dependencies, from CMake's file API in the
  build folder (codemodel-v2): each target's folder (less the folders of
  other CMake directories and Rust crates, and less the files tests name),
  its listed sources, a Corrosion crate's Rust closure (`cargo metadata`,
  with the files the crates include and the modules they take in from
  outside their folder with `#[path = "…"]`, mitcad#6482;
  for the bridge, which may link the Rust library by its file, the closure
  of `mitcad_ffi`, mitcad#4428; a program over the shared core of a Linux
  debug build counts with the core's libraries it names, not with the whole
  shared library, mitcad#2042);
  the build files (the top-level `CMakeLists.txt` and `CMakePresets.json`,
  `cmake/`, `triplets/`, `third_party/` with the OCCT port and its patches,
  `vcpkg.json`, `rust-toolchain.toml`); the compiler and its version (the
  file API's toolchains-v1) and the build's options (`MITCAD_*` switches
  and the build type of `CMakeCache.txt`);
- the fingerprints of the fixtures it requires.

Markdown documents count for no test, and the release's version is left
out of the files `release.sh version` sets for every release (the
top-level `CMakeLists.txt`, `vcpkg.json`, `core/Cargo.toml`,
`core/Cargo.lock`): otherwise no fingerprint would ever repeat. A different
compiler or compiler version, other options, another OCCT patch or any
changed source the test is built from runs it. Without the file API's
reply every fingerprint covers the whole tree (the release scripts ask for
it before they configure: `.cmake/api/v1/query/codemodel-v2` and
`toolchains-v1` in the build folder); without a fingerprint (ctest cannot
list the tests, no `CMakeCache.txt`) every geometry test runs.

The passes are kept per platform (`std::env::consts::OS`) in a folder that
outlives the build folders, beside the release's persistent cargo folder:
`DIR/<platform>/<test>`, a line per fingerprint, `<fingerprint>\t<release>`
(the release and RC in which it last passed), the last 20 of each test.
After the run the fingerprint of each geometry test that passed is kept
with this gate's release; the platforms' records never mix, also in a
shared folder.

The run's first lines and its `report.txt` say what was decided, after the
results line:

```
Release fingerprints: 120 of 165 geometry tests skipped (passed with the same fingerprint in an earlier release gate on windows), 45 run
  Skipped geometry.sheet (last passed in 0.62.0-rc2)
  ...
Release fingerprints kept: 45 passes as 0.63.0-rc1 in C:/dev/release-passed/windows
```

or `all 165 geometry tests run: first release with fingerprints on linux`
when the platform has no record yet (the first release after this
landed), or `all 165 geometry tests run (--all-geometry)`, which forces
every geometry test to run (its passes are kept as usual).
`<out>/release-skipped.tsv` lists the skipped tests (name, fingerprint,
the release they last passed in); the release scripts copy it into the
platform's release report. The skipped tests are not in `results.tsv`.
The time saved is read from the release timelines, not measured apart.

## Cluster nodes

Diskless build and test nodes can take tests beside the machine of the run
(mitcad#2843, `src/cluster.rs`, `src/remote.rs`). Everything is behind one
switch, off by default:

- **The switch.** `--cluster DIR`, else the variable `MITCAD_CLUSTER`,
  names the cluster's folder. Only while the file `DIR/enabled` exists and
  `DIR/nodes.txt` lists nodes (a line each: `ip mac hostname seen`, as the
  cluster's DHCP script keeps it) does a `--schedule` run use them.
  Without the folder, with the switch off, with `--no-cluster`, in
  `--measure` mode and in a dry run, the run is exactly as without nodes:
  the same output and the same `results.tsv` (no host column). A dry run
  with the switch on says so (`Cluster switched on: N nodes listed`) and
  asks no node. Delete `enabled` to turn the cluster off at once; a run
  that has started keeps its nodes.
- **Nodes kept out by the cluster's watch** (mitcad_private#374,
  `cluster::KEPT_OUT`). The file `DIR/state/kept-out` lists the nodes the
  cluster's watch keeps out (a node whose NFS session is held at one or
  two slots, or whose I/O stalled, until it has been drained, reset and
  found healthy), a line each: `ip since reason...` (the address, or the
  node's name, first; the rest is free text shown in the reasons). The
  watch writes it whole and renames it into place, so a reader never sees
  half a file. A node listed there gets nothing new from any of the
  runner's dispatchers, and every one of them reads the file as often as
  `nodes.txt`: a run leaves it out at its start (not asked, `node-b left
  out: kept out by the cluster's watch (state/kept-out: ...)`; a dry run
  counts it, `Cluster switched on: 2 nodes listed, 1 more kept out ...`);
  a running run reads the file again every 30 s and starts no new test on
  a node listed there while its running tests end there (`testrun: node
  node-b takes no new test: ...`, and `... takes tests again` when it is
  no longer listed); the queue service leaves it out of its nodes at its
  30 s re-read of the list; a heavy step on a node (`--step-on-node`)
  leaves it out at each try while it waits. A missing or unreadable file
  keeps no node out. A cluster folder of its own whose `enabled` is a link
  to the cluster's (the release build's, with its own `nodes.txt`) and that
  has no `state/kept-out` of its own reads the one in the folder the link
  points into (`cluster::kept_out_file`).
- **At the start** each listed node is asked: its agent
  (`http://<ip>:9101/`, JSON with `mem.total`, `mem.available`, a load per
  thread in `cores` and the load in `cpu`; `mem.reserved_unused`, what the
  node's compile and import scopes, `run-p*-i*.scope` with a `MemoryMax`,
  may still grow into, is taken off `mem.available`, 0 when the agent
  tells none) must answer, and the node must
  run a probe within 30 s: `ssh <ip> <this runner> --node-exec`, which runs
  `ctest --version` in a systemd scope in the run's working folder (the
  runner, the build tree and the test data are on the shared file system at
  the same path; its output in `<out>/nodes/<host>.probe.log`). A node that
  fails either is left out with the reason (`Cluster: 2 of 3 listed nodes
  take tests: ...` and `node-c left out: ...` in the run's first lines and
  the report). ssh runs with `BatchMode`, a 5 s connect timeout and
  keep-alives that give up after 15 s of silence; `MITCAD_CLUSTER_USER`
  names the user on the nodes (default: ssh's, the runner's own).
- **A test on a node.** The runner starts `ssh <ip> <runner> --node-exec`
  and writes the job to its standard input, one line of JSON: the working
  folder, ctest's command line as for a test here, the runner's environment
  (without its own session's variables: display, session bus, runtime
  folder, home, ssh) with the test's variables on top (a corpus test's
  children, its tables), its log and its memory limit. On the node the same
  program starts the test as here (`sys::spawn`: a systemd scope with
  `MemoryMax`, the working set sampled, `wait4`'s CPU time) in the job's
  working folder, set for the started test alone (`Spec::cwd`; the node's
  process itself never moves there, mitcad#5203: a process-wide move raced
  with other jobs started on parallel threads), its output into
  the test's log on the shared file system, and answers with one result
  line (exit, CPU time, peak, killed for memory), which ssh brings back
  into `<log>.node`. The test's timeout is kept by the runner: it closes
  ssh's input, the node's side sees its input end and kills the test. The
  test's result, its profile run (with the node's load) and its quoted
  failure lines are taken as for a test here.
- **Files written a moment ago.** A node's NFS client may keep a file's
  absence cached for up to a minute after an earlier lookup missed it: a
  crate's test binaries linked on the runner's machine just before their
  tests start were "no such file or directory" on a node (bundle-dev-214,
  mitcad#2906). The job names the files its command reads that the
  runner's machine sees as it sends it (`needs`: ctest when given by its
  path, and for a crate's test its table of test binaries and the package's
  binaries in it, `crates::reads`). Before it starts the command the node
  waits until it sees each of them: while one is missing, it opens and
  reads the nearest folder of it that exists (which makes the client check
  the folder with the server and drop the cached absence) and looks again,
  twice a second, for at most 90 s (`remote::wait_visible`). A file still
  not visible then is the node's fault: it answers with the reason, and the
  node is lost for the run and the test runs again elsewhere. A file the
  runner's machine does not see is not named, so a really missing file
  fails the test at once, as before; a runner that names none (an older
  one) is understood too. Being there is not enough (mitcad#3021): the job
  carries each file's modification time as the runner's machine saw it
  (`modified`), and the node waits until the file it sees is that new too
  (within 2 s, for file systems that keep coarser times), so that a binary
  an earlier build left at the same path, still in the node's cache, does
  not run in place of the one linked a moment ago.
- **Placement: the nodes first** (the default since mitcad#2870). At each
  decision the nodes are asked first: a node that admits a ready test takes
  it, and only when no node takes any is the machine of the run asked. Of
  the tests it admits then (by its usual rules: its memory budget, its CPU
  gate, the first claim on memory), it starts first those that cannot go
  to a node (`cluster::stays_here`, `cluster::here_first`: predicted larger
  than any node can take, a fixture's setup or cleanup, RUN_SERIAL, a test
  that lost its node twice); a test a node could run starts here only when
  no node takes it now, so a run never waits on full nodes while this
  machine has room (a rerun excepted: it waits for an idle node, below). Why the nodes first: with this machine first (the order of
  mitcad#2843) it took every test it could start, the nodes got only what
  it refused, and in the first bundle checks with nodes (bundle-dev-199
  and -200, 30.11.2026) it took 182 to 194 tests, long ones among them,
  while the tests only it can run waited: the cargo test build (a
  fixture's setup with a peak of 21 GiB) started only at 8 and 13 minutes
  and then ran 25 to 33 minutes with the nodes idle (each node busy 150 to
  400 s of a 40 to 49 minute run). The machine of the run is also the one
  that builds the next bundle meanwhile. `--local-first` (or
  `MITCAD_CLUSTER_LOCAL_FIRST=1`, which the check's UI step reads too)
  keeps the old order: this machine first, a node only when nothing more
  starts here. The run's first lines and its report say which placement
  it used (`Placement: ...`).
- **Up to a node's threads.** In those checks the nodes did take tests up
  to their threads when tests were ready (up to 20 at once on a node of 20
  threads, in the first five minutes); later they ran one test or none
  because the tests left were those of this machine or waited for the
  cargo test build: the order, not the CPU gate, the agent's load reading
  (the whole node's CPU share, 0 to 100) or the lane. A node takes tests
  up to what its processor runs at full speed, rounded (`max_parallel`,
  below; its threads before mitcad#4946), its CPU gate (0.9 of what its
  processor runs at full speed, below, by the running tests' predicted
  cores, or its measured busy threads where more) and its memory budget
  (`cluster::node_budget`). The cluster's folder can let it take more, as
  long as its memory holds them (next but one).
- **By what its processor runs at full speed** (mitcad#4938). A node's
  20 threads are 6 performance cores with two threads each and 8
  efficiency cores. Up to about 6 busy threads each gets a performance
  core of its own; past that, threads share a performance core or run on
  an efficiency core and every test there slows, though a booking of 20
  equal cores still shows room: a test of 1.4 cores ran
  127 s beside 10.5 busy threads and 92 s beside 7, with no neighbour past
  its booking. So a node is booked by its capacity in threads' worth
  (`Reading::cores`, `processor::Processor::capacity`): each core's first
  thread 1, each further thread of a core a share (`second-thread`,
  0.25 by default) and an efficiency core a share of a performance core
  (`efficiency-core`, 0.5): 6 + 6 × 0.25 + 8 × 0.5 = 11.5 for those
  nodes, so at most 10.35 threads' worth of tests (0.9 of it) instead of
  18. The tests' predicted cores and the agent's busy threads (its load
  times its threads, `Reading::cpu_share`) are counted against that, and
  it rounded is its most tests at once, at most its threads (mitcad#4946,
  `cluster::node_limits`: 12 for those nodes, not 20; tests predicted at
  less than a core each passed the CPU gate long after the processor was
  full). Booked by their 20 threads, the nodes filled up to 18 busy
  threads, and `cli.f3d_edit_reported` (116 to 137 s alone) ran 230 to
  380 s and `cli.f3d_mirrored_assembly` (87 to 101 s) 153 to 296 s beside
  10 to 19 busy cores of other tests, their CPU time 1.6 to 2 times as
  long; booked by 11.5, two tests of two cores each have 6 one-core tests
  beside them, not 14. The run's probe reads each node's
  processor (`--node-exec` answers with it, read from the node's `/sys`:
  the threads of each core, and the efficiency cores by the kernel's
  `cpu_atom` list, else by a capacity or highest clock below 0.8 of the
  fastest core's); the queue's service, which runs no probe, reads it once
  over ssh (`processor::DUMP_COMMAND`) and places nothing on the node for
  up to 8 s while it does. A node whose processor is not read, or read
  with another thread count than its agent tells, counts its threads as
  before. The shares are the owner's trade-off between tests at once on a
  node (the check's length) and steady test times (the timing alarm's
  use): a file `processor-shares` in the cluster's folder sets them
  (lines `second-thread 0.25` and `efficiency-core 0.5`; `1` and `1` book
  the threads as before; and `whole-core-from 75`, `tests-per-thread` and
  `cpu-gate`, below), read at a
  run's start and by the service with the node list. The run's first line names each node's capacity
  (`20 threads, 11.5 at full speed: 6 performance cores (12 threads), 8
  efficiency cores`) and the service's state file its `cores`. Through
  the queue ([below](#one-queue-for-the-cluster)) the booking of a
  check's queued entries is the service's, not the check's runner's: they
  are booked by the processor only once the queue's program is a runner
  with this rule (`--queue-install`). A check whose runner has it while
  the queue's program does not says so under its placement line (other
  placement rules than this runner's), and its tests stay booked by the
  nodes' threads (mitcad#5045: bundle checks ran a runner with this rule
  while the queue still ran an older one). Each test's booking is
  `results.tsv`'s `predicted_cores`, beside its `cpu_s / wall_s`.
- **Past full speed, as long as the memory holds them** (W-133,
  `processor::Overcommit`, `schedule::with_settings`). In a full run on
  30.12.2026 seven nodes had 7 to 29 GB of memory booked in all, with at
  least 6.8 GB free on each: the 12 tests at once of a node of 20 threads
  (10 beside a long entry), and before them the CPU gate, ended the filling.
  Two lines in the cluster folder's `processor-shares` file let the nodes'
  processors be overcommitted, so that a node takes tests while their booked
  memory fits its budget:
  - `tests-per-thread F` (above 0, also above 1): a node's tests at once for
    each of its threads, in place of what it runs at full speed. `1.5` is 30
    on a node of 20 threads. A long entry there does not lower this number
    to the whole cores.
  - `cpu-gate F` (above 0, also above 1): the nodes' CPU gate, in place of
    every client's `--cpu-gate`, so also for the UI entries of the check
    script's `--queue-ui`, which names none. It is a share of what the node
    runs at full speed (of its whole cores beside a long entry): with `2` the
    running tests' predicted cores may be twice that, and as the measured
    load is 1 at most, above 1 it holds nothing back.

  Each holds by itself. `tests-per-thread` alone still leaves tests of about
  a core each at the CPU gate (10 of them on those nodes), so overcommitting
  the processors takes both lines. Without a line everything is as described
  above; the values are to come from a measurement. A timing-sensitive test,
  and one that runs alone (RUN_SERIAL, a rerun), starts by the limits without
  the settings, and so does everything else on a node while a
  timing-sensitive test runs there. The machine of the runs keeps its own
  limits. The file is read as the other lines are (at a run's start, by the
  service every 30 s), and the run's first line names what is set (`20
  threads, 11.5 at full speed: ...; up to 30 tests at once; CPU gate 2`).
  Through the queue the settings hold once the queue's program knows them
  (`--queue-install`). Nothing of them is in the requests or the answers: an
  older service passes over the lines and places as before, and an older
  client's entries are placed by them as any other's. How time limits bear
  such a node is [below](#a-time-limit-under-load-w-133).
- **A long entry keeps a core of its own** (mitcad#4906,
  `schedule::whole_cores`). While a long entry (predicted 240 s or more,
  `schedule::long_entry`) runs on a host, and for a long entry itself, the
  host's CPU gate counts its whole cores, one thread on each core, instead
  of what it runs with every thread busy: on a node its capacity without
  the cores' further threads (`Reading::full_cores`,
  `processor::Processor::whole_cores`: 16 for 16 equal cores with two
  threads each, 6 + 8 × 0.5 = 10 for the nodes of 6 performance cores
  with two threads and 8 efficiency cores), on the machine of the run its
  cores (`processor::whole_cores_here`, from its own `/sys`, where read
  with as many threads as the run counts). The busy threads, the running
  tests' predicted cores and the tests at once (at most the whole cores,
  rounded) are counted against that, so the busy threads stay within the
  cores and the system's scheduler gives every thread a core of its own.
  Counted by its capacity (20, 0.9 of it: 18 busy threads on 16 cores),
  a full node ran some cores with two tests, and a one-thread test whose
  core's other thread was busy did less work per CPU second: the long
  fillet tests took up to twice their CPU time (`fillet_web_pocket_cusps`
  105 to 124 s alone, 209 to 284 s on full nodes; `fillet_pocket_rims`
  262 s at a load of 0.75 and 345 s at 0.92), and as the long entries
  start first and run beside the most other tests, they lost the most.
  Beside a long entry such a node now takes 13 one-core tests (14 busy
  threads), not 17; a long entry waits for a node with room on its cores
  (a node is held for it as before), and with no long entry on it a node
  fills up to its capacity as before. A host whose processor is not known,
  or whose cores have one thread each, is unchanged. Through the queue
  this holds once the queue's program has the rule (`--queue-install`);
  the machine of the runs' whole cores come with each client's rules
  (`full_cores`, 0 from an older client: its cores).
- **On a node, from 75 s on** (mitcad#4906, round 3,
  `schedule::core_wall`, `Limits::whole_core_from`). The fillet and flex
  tests the rule was made for are predicted at 87 to 200 s from their
  calm runs, below the long entries' 240 s, so on the nodes it never
  held for them. From bundle-dev-1007 to -1060, after
  `NODE_WALL` had moved them off the machine of the runs, they took 1.2
  to 1.3 times their calmest run's CPU time at the median (up to 1.5
  times) on the nodes of 6
  performance cores with two threads each and 8 efficiency cores, more
  where more of the node's threads were busy (`geometry.flex_route` 171
  to 176 s at 0.39 to 0.44 of its 20 threads, 184 to 206 s at 0.47 to
  0.56). So on a node an entry that is not a UI entry and is predicted at
  75 s or more (`cluster::NODE_WALL`, the entries that wait for a node)
  keeps a whole core as a long entry does: while one runs there, the
  node's gate counts its whole cores (10 for those nodes, so about 9 busy
  threads instead of 10.35 threads' worth and at most 10 tests at once
  instead of 12). A UI entry keeps the long entries' 240 s, as for
  `NODE_WALL`. The machine of the runs keeps the long entries' rule only:
  such entries start there only when no node will take them, and a run
  without nodes would otherwise count half its threads for most of its
  length. The line `whole-core-from SECONDS` in the cluster's
  `processor-shares` file sets the wall time on the nodes (at least 1 s;
  `whole-core-from 240` keeps the long entries' rule only, more tests at
  once on a node; a value above 240 counts as 240), read as the shares
  are. Through the queue it holds once the queue's program has the rule.
  **What it gave** (mitcad#4906, measured): the queue took it on
  18.12.2026 at 10:20 UTC; bundle-dev-1071 and -1072 ran the four tests
  on nodes beside 5.5 to 8.7 busy threads on average (4 to 17 in
  bundle-dev-1064 to -1070 before it), so the gate held. Their times did
  not come near their calm ones, in seconds of CPU time against the
  calmest node run: `fillet_pocket_rims` 179 and 180 against 149 (164
  in the ticket), `fillet_roof_slab` 78 and 104 against 66,
  `fillet_web_pocket_cusps` 80 and 88 against 70 (60 once),
  `geometry.flex_route` 181 and 189 against 140. The number of busy
  threads does not explain the spread: the 104 s run had about 3 tests
  and 7 busy threads beside it, the 78 s one about 6 tests and 9 threads,
  and calm runs of 66 to 71 s had 4 to 8 threads beside them. What the
  history does not record, and what the rule cannot choose, is the core
  the system runs the test on (a performance core, its second thread or
  an efficiency core); keeping that fixed needs the test pinned to a
  performance core, or fewer tests per node, which is the owner's choice.
- **Which node.** The nodes are asked in the order of their room
  (`cluster::room`: the share left of the scarcer of their memory budget
  and their processors; of equal rooms the one with fewer tests running,
  then the first listed). Each node takes the test `schedule::pick`
  chooses among the ready tests it admits (`cluster::place`,
  `schedule::admit_node`); a UI entry goes to the node with the fewest UI
  entries running among those that take it, so the UI entries spread
  evenly over the nodes. By the same predicted memory, cores and rank as
  here, within the node's own limits: its budget (its running tests'
  predictions plus its available memory less `--node-reserve`, 2G by
  default, less the predictions of the tests started on it since the
  agent's reading, at most 85 % of its memory and never into the reserve,
  `cluster::node_budget`), what its processor runs at full speed as its
  cores and, rounded, as its most tests at once, its own load (its busy
  threads over those cores) for the CPU gate and the timing-sensitive
  tests, and
  its own UI entries at once (`--ui-max` or `MITCAD_UI_JOBS` per host, each
  test's room among the UI entries on its host). An idle node takes only a
  test that fits its budget. Tests that stay here: those predicted larger
  than a node can take (the big imports, the cargo test builds), those that
  set up or clean up a fixture, RUN_SERIAL tests and a test whose node was
  lost twice. RUN_SERIAL and resource locks hold across the hosts (the
  build tree is shared): nothing starts on a node beside a RUN_SERIAL test,
  and a lock held here holds there.
- **Reruns on idle nodes** (mitcad#2870). A rerun (after its memory limit,
  after failing beside other UI entries, after its node was lost) runs
  alone on its host, not alone across the hosts as before
  (`Candidate::serial` tells RUN_SERIAL apart). With the nodes first it
  goes to an idle node before anything else is placed (`cluster::place`),
  as many at once as nodes are idle (the highest rank first), and never
  starts here while a node could take it (`cluster::here_first`); when no
  node is idle, the busy node with the fewest tests running takes nothing
  more until it is (one node held for each rerun that waits), so a rerun
  waits for one node only. A rerun that no node can take (larger than a
  node) runs here, alone here. A rerun after its node was lost is the
  exception (mitcad#3517, `Movable::node_lost`): it still goes to an idle
  node first, but when none takes it now it starts here, beside the other
  tests. Waiting for an idle node only hung a check: the other checks'
  entries in the queue kept every node busy (the node held for the rerun
  is held only from its own client), and the run slept with its last test
  waiting and nothing running.
- **Long entries off a busy machine of the run** (mitcad#3963,
  `cluster::for_a_node`, `Movable::for_a_node`). While the machine of the
  run is at or above its CPU gate by its measured load (it builds the next
  bundle), a test predicted to run at least 240 s that a node could take
  does not start there (`cluster::here_first`, the queue's `here` too):
  a node that admits it takes it before anything but the reruns
  (`cluster::place`), and while none does, the node with the fewest tests
  running that could take it is held for it as for a rerun. Once the load
  falls below the gate it may start here as before; one that no node can
  take, and a rerun after its node was lost, start here as before. In big
  bundle checks such an entry ran 1095 s on the busy machine of the run
  against 650 to 710 s on a node, the check's last entry.
  **Also while that machine is calm, if a node will take it** (mitcad#4067,
  `cluster::will_take_any`): a node that admits it now, or one that could
  be held for it (`cluster::drains_to`: tests running, refusing it only
  for what those free, a budget that holds it once they have ended). The
  load alone did not keep it off: at the compile gate the machine of the
  run is calm for a moment (its build has just ended, its tests have not
  started). In a big check an entry predicted 544 s and 4.2 GiB found the
  nodes full of the check's longer entries at the gate, started here, ran
  1307 s while the check's own tests filled this machine (498 s on a node
  in the next check) and ended the run 11 minutes after the rest. When no node will take it (no node, none whose memory ever
  holds it, an idle one that refuses it) it starts here as before.
  **From 75 s on, not only long entries** (mitcad#4906,
  `cluster::NODE_WALL`, `cluster::node_wall`): every entry predicted at
  75 s or more that is not a UI entry waits for a node in the same way;
  only the long entries go ahead of the rest and have a node held for them
  (below), so a shorter one waits until a node admits it in the usual
  order. Since their predictions come from calm runs (mitcad#4946), the
  long fillet and flex tests are predicted at 87 to 200 s, below the long
  entries' 240 s, and started here whenever no node took them at that
  moment. This machine also compiles the next bundle and the agents'
  builds (a load average near 100 on its 32 threads), so both threads of
  its cores are busy: `geometry.fillet_web_pocket_cusps` took 209 to 211 s
  of CPU here against 123 to 141 s on the nodes, `geometry.flex_route`
  305 s against 183 to 196 s, and the 60 to 240 s tests that started here
  took 1.2 to 1.4 times their CPU time on the nodes (bundle-dev-963 to
  -966), while no long entry ran here. 75 s is above the guess of a test
  with no history (`--default-wall`, 60 s), so such tests still start here
  while the nodes are full. UI entries kept 240 s until
  mitcad#7329 (below): their rooms were learnt
  mostly here and each host has its own cap of them.
  `cli.f3d_edit_reported` is one of them (mitcad#4946): predicted 177 to
  235 s from its runs on nodes, it started here at the compile gate in 11
  of the 18 checks from bundle-dev-952 to -966 (this machine calm for a
  moment, the nodes at their CPU gate, 1 to 7 tests each) and ran 292 to
  401 s here against 170 to 258 s on a node; in the two checks where only
  its runs here were among its last five (predicted 363 and 391 s) it was
  a long entry and went to a node. The 82 tests then predicted 120 to
  240 s ran 90 times here in those checks (18 of them; a mean of 287 s, 40
  times over 300 s) and 423 times on a node (a mean of 160 s, 11 times
  over 300 s). In bundle-dev-967 to -978 it still started here (312 to
  412 s) although the runner of the checks from bundle-dev-975 on had this
  rule: those checks ran a pin on trial, and the queue, which decides
  where a queued check's entries start, still ran the confirmed pin's
  runner from before it (rules 59bbe2b3fd08 against the trial's
  63431a5e4e9b; [the queue's program](#one-queue-for-the-cluster)).
  **From 5 s on with a history, UI entries too** (mitcad#7329, mitcad#7460,
  `cluster::WAIT_WALL`, `cluster::node_wall`): an entry predicted from its
  own runs (`Prediction::known`, `Entry::known`) at 5 s or more waits for a
  node in the same way; one whose time is a guess keeps 75 s, or 240 s for a
  UI entry, so that a run without profiles still uses this machine. The
  timing alarm had named 22 tests at once. In the bundle checks of 21 to
  27.12.2026 the entries of 10 to 75 s that started here took 2.1 times their
  node time at the median (1.4 to 1.5 times the CPU time), the UI entries 1.7
  to 1.9 times, and on the nodes both kept their times. About a tenth of them
  started here in each check, others each time, so two of a test's last three
  runs were often enough such ones: counted from those shares, some 70 tests
  of 10 to 75 s look slower at any time without any change of their own
  (the entries above 75 s that are no UI entries: 0.06). Moving them gives
  the nodes about a tenth more work, less than they took here. When no node will take such an entry (the nodes run their
  most UI entries at once, say) and this machine is below its CPU gate, it
  starts here as before.
  The check script's UI step asks the queue with a new process each time,
  which cannot measure a load and says 0. So the service measures the load of
  its machine itself every 5 s (`LOAD_EVERY`, `Service::load`,
  `Rules::measured`) and counts the higher of the two for what waits for a
  node, not for what only this machine runs (a UI rerun starts as before).
  Tested in
  `cluster.rs` (the bounds) and `queue.rs` (the reported design test and a UI
  entry waiting for a full node and going there once it has room, a new test
  and one of a few seconds starting here on a calm machine; a UI entry kept
  off this machine by the service's own load, a UI rerun not).
  **From 5 s on** (mitcad#7417, the same `cluster::WAIT_WALL`): of the
  entries of 5 to 10 s about 33 still started here in each bundle check of
  20 to 27.12.2026, at 1.7 times their node time at the median, and a fifth
  of those runs were 10 s and 30 % over it, which the timing alarm counts as
  slower (`cli.draft_parting_line`: 7 s on the nodes, 20 and 28 s here).
  They are 250 s of node time a check in all. Of those of 3 to 5 s one run
  in 25 was, so they still start here.
  mitcad#7460 counted them again: in bundle-dev-1333, the first check whose
  queue ran the rule of mitcad#7329, 33 tests of 10 s or more still started
  here (90 in bundle-dev-1328), but 147 of 5 to 10 s did, beside compiles at
  a load of 0.93 to 0.96. Three of those (6 to 10 s on a node, 16 to 21 s
  here in two checks in a row) were in the timing alarm of 11 tests. Eight
  nodes take all of them in some 20 s.
  A placement rule works only once the queue's service runs a runner that
  has it ([the queue's program](#one-queue-for-the-cluster)): in
  bundle-dev-1329 the nine UI tests of mitcad#7417 ran here at 1.9 to 2.8
  times their node time, by the rules from before mitcad#7329 and
  mitcad#7341, though both were on `dev` by then.
  **A node refusing by the lane's share** (mitcad#4946,
  `cluster::drains_to`): while the check's priority lane waits, a node
  whose other tests hold more than their share of its memory
  (`--lane-share`) refuses an entry outside the lane before its load is
  read. That share is freed as those tests end, as a slot is, so such a
  node will take the entry (`cluster::will_take`) and it waits for the
  node; before, a node at its CPU gate refused it for the lane's share,
  counted as one that would never take it, and with every node so the
  entry started here. A long entry is not held back by the lane's share,
  so the nodes held for one are the same.
- **A node held for a long entry** (mitcad#4038, `cluster::drain_for`).
  Every long entry (predicted 240 s or more, `schedule::long_entry`; a
  rerun keeps its own rule) goes to a node that admits it before anything
  but the reruns (`cluster::place`). While none does, a node is held for
  it: one with tests running that refuses it only for what those tests
  free when they end (a slot, memory, the load), whose budget holds it
  once they have ended, the one with the most memory free now. The held
  node takes nothing else until it admits the entry. At most half of the
  nodes (at least one) are held so at once (`cluster::long_holds`). An idle
  node that does not take it, or one too small for it, is not held: it
  would wait for nothing. Before, each slot and each GiB a node freed went
  to a shorter entry that fitted: in a big check the longest entry
  (4.2 GiB predicted, nodes keeping 2 GiB of 4 to 8 GiB available) found
  no node with room, waited minutes after the compile gate while hundreds
  of short entries started, and ended the run. Through the queue the hold
  holds across its clients ([below](#the-test-queue)).
- **A node that stops answering.** When a test's ssh ends without a result
  line (no connection, the connection lost, the node could not start
  ctest), or the node's agent has not answered for 20 s, the node is left
  out for the rest of the run: its running tests are given up and run again
  as reruns, alone on an idle node (mitcad#2870; the note `ran again alone
  on <node> after its node <host> was lost`), or here as soon as no idle
  node takes them (`ran again here ...`, mitcad#3517), and here after a
  second lost node; the node's attempt counts for
  nothing. The run never fails because of a node. An ssh that ends with
  exit 255 and says nothing was signalled on this machine (OpenSSH exits
  so on SIGTERM; a node that cannot be reached always says why): while the
  node's agent answers, the node stays in the run and the test runs again,
  its attempt counting for nothing (`its ssh to <node> was cut ...`); the
  same test cut a second time, or a node whose agent is silent too, is a
  lost node as above (mitcad#3451: a stopped check's ssh's, ended before
  the runner, left four sound nodes out).
- **The report** names the nodes, each node's tests and any node left out
  during the run (`node-b: 41 tests started; left out at 12:30 (...), 2 of
  its tests ran again here`); its failures and longest tests name the node
  they ran on (`(on node-a)`); `results.tsv` gets a last column `host`
  (`local` for the machine of the run, else the node's name); `status.txt`
  a `node` line for each node left out. Since mitcad#2870 it also says the
  placement and, per host (`local` and each node), how many tests ran
  there, their CPU time, the share of the run's wall time the host had a
  test running and the most tests at once (`report::hosts_lines`), so that
  an imbalance shows: `node-b: 0 tests, CPU 0 s, busy 0 %, at most 0 at
  once`.
- **UI tests of the Linux check.** `tools/check-all.sh` runs its UI tests
  itself (`tools/ui-*-test.sh`). With nodes, `mitcad-testrun
  --cluster-nodes` (with `--ctest xdotool`: the probe runs `xdotool
  --version`, which the UI tests need) prints the nodes that take work
  (`address<TAB>name`); the UI step then runs its tests `MITCAD_UI_JOBS`
  at once on each host, the nodes first (mitcad#2870): each waiting test is
  offered to the node with the fewest UI tests running first (of equal
  counts the first listed), and to this machine only when no node takes
  it; with `MITCAD_CLUSTER_LOCAL_FIRST=1` this machine first and the nodes
  in their listed order, as before. (In bundle-dev-199 and -200 the old
  order, each test to the first host in the list with room, gave one node
  a single UI test beside 11 to 13 on the others.) The tests that failed
  among the others ran again after them each alone on an idle node
  (mitcad#2870); since mitcad#2886 a rerun counts as sensitive to load and
  runs only on this machine, `MITCAD_UI_RETRY_JOBS` at once, as with
  `MITCAD_CLUSTER_LOCAL_FIRST=1` (bundle-dev-205: `ui-orbit-screens`
  failed on nodes in both its runs). A test on a node
  through
  `mitcad-testrun --on-node <address> --log <its log> --time-limit <seconds>
  -- <command>`, which
  runs the command there in this folder with this environment, each UI
  test on the node's own Xvfb display, and exits with its status, or 75
  when the node was lost: the test then runs again here and the node takes
  no more. What a failed test keeps (the application's log, its crash
  reports, its pictures of the screen at the failure,
  `ui-<name>.fail-<line>.png`, mitcad#5742) it writes into the check's log
  folder, `MITCAD_UI_LOG_DIR`, which the node gets with the environment and
  sees on the shared file system, so they are beside the test's log when it
  ends. Each test's room counts the UI tests beside it on its host.
  With nodes the UI step runs beside the ctest step (mitcad#2886): its
  tests start on half of the nodes when the build is done, and the runs of
  the ctest and corpus steps leave those nodes out (`--no-node ADDRESS`,
  repeatable: the node is left out of the run with that reason, by address
  or name), so that a test with a time limit never shares a node's
  processors with a dozen UI tests (bundle-dev-205: `geometry.port.0007`
  got 8.5 s of CPU in 12.3 s on such a node and ran past its 8 s). The
  machine of the run takes UI tests once the ctest step has ended, the
  other nodes once the corpus step has too; a UI test sensitive to load
  (its room below the cap, or a rerun) runs only on the machine of the run.
  With the cluster's test queue answering, the check uses no such split:
  its steps place their entries through the queue
  ([below](#one-queue-for-the-cluster)).
- **The check's heavy steps** (mitcad#2995): the build, clippy, the crates'
  test build and the corpus run each on a node of its own, the rest of the
  check here ([below](#a-checks-heavy-steps-on-nodes)).

What a node needs: the same system as the machine of the run (glibc, Qt
runtime, Mesa, fonts), `ctest` (cmake) and, for the UI tests, `Xvfb`,
`xvfb-run` and `xdotool` on its `PATH`; the user's systemd (`systemd-run
--user --scope`, which an ssh login starts through `pam_systemd`); sshd
taking the runner's key; and its agent on port 9101.

The test folders are in the build tree, which the hosts share, so a test
makes its per-run state (locks, the web browser component's profile:
`tools/ui_web_profile.py`) fresh in each run or keeps it in its own
[temporary folder](#temporary-folders); what a run on another host
left there must not stop it (mitcad#2876).

A test script that runs on a node uses only what every node has (mitcad#2887):
no `file` (a node has none; `ui_png_size` in `tools/ui-test-lib.sh` reads a
PNG's size), awk that works in mawk (a node's `awk`; mawk 1.3.4 20260129 keeps
the previous line's `NF` after a `split()` of a field, so `$(NF - 1)` reads the
wrong word: take the words from `split($0, w, " ")`), and no sort whose result
depends on the host's sort or locale (two plain matches instead of counting
`sort -u` lines). Where distinct lines must be counted, `LC_ALL=C sort -u`
compares them byte by byte: in en_US.UTF-8 a node's `sort -u` takes lines that
differ only in a point or a minus as one (`8.6 mm` and `86 mm`, `(20.000` and
`(-20.000`), so `ui-drag-proxy` counted a drag through 8.6 and 86 mm as one
value fewer than the proxy drew (mitcad#2917).

The tools a node has, which a UI test script must allow for (mitcad#2916):
- **sort** is uutils coreutils sort 0.8.0, and the tests run in
  en_US.UTF-8. Its collation takes lines that differ only in punctuation or
  a sign as equal, so `sort -u` keeps one of `8.6 mm` and `86 mm`, of
  `(20.000` and `(-20.000`, and `sort | uniq` may not bring equal lines
  together. Every `sort -u` and `sort | uniq` in the UI test scripts
  (`tools/ui-*.sh`, their libraries) therefore runs as `LC_ALL=C sort -u`
  (`LC_ALL=C sort | LC_ALL=C uniq`): the lines are compared byte by byte, as on
  any host. A sorted list that a test compares with another uses the same
  `LC_ALL=C` on both sides.
  Only that one command gets `LC_ALL=C`, never the whole script: the
  application started by it would get the C locale as well.
- **awk** is mawk 1.3.4 20260129. Once a program has read `$NF` on a line, a
  later line's `NF` keeps the earlier line's value until a field of the new
  line is read: `NR == 1 { x = $NF } NR == 2 { print NF, $(NF - 1) }` prints
  line 1's count and the wrong word (what mitcad#2887 saw in
  `ui-guide-toolbar`; the `split()` there was not the cause). `$NF` alone and
  `NF` in a program without `$NF` read the right line. A program that needs
  both takes the words from `n = split($0, w, " ")` and uses `w[n]`,
  `w[n - 1]`. No UI test script mixes them now.
- **No `file`**: `ui_png_size` in `tools/ui-test-lib.sh` reads a PNG's size.

The placement is tested with fake nodes (`cluster.rs`, `schedule.rs`:
the node with the most room first, the big tests, fixtures and RUN_SERIAL
tests staying here, a node's own memory and UI entries, locks and tests
alone across the hosts, a node filled up to its threads, a node of
performance and efficiency cores filled up to what it runs at full speed
and a test of 1.4 cores kept off it beside 10.5 busy threads (mitcad#4938;
`processor.rs`: the processor read from a node's `/sys` and the shares'
file), two two-core tests on such a node with 6 one-core tests or 10
tenth-of-a-core tests beside them, not 14 or 18 (mitcad#4946), a node of
16 cores with two threads each taking 13 one-core tests beside a long
entry or one of 75 s to 240 s (mitcad#4906, round 3; 17 with
`whole-core-from 240`, and beside a UI entry of 200 s) and 17 beside one
below 75 s, and a long entry kept off such a node
beside 15 busy threads where a one-core test still starts, an entry of
140 s kept off the machine of the run while a busy node will take it,
with no node held for it, as `cli.f3d_edit_reported` of mitcad#4946, also
when that node refuses it now by the lane's share (mitcad#4906;
`schedule.rs`: the same on the machine of the run, the tests at once
beside a long entry its whole cores; `processor.rs`: the whole cores of a
processor), a node taking 30 tests, 29 beside a long entry, where the
cluster's folder sets 1.5 tests a thread and a CPU gate of 4, none without
memory, and the timing-sensitive tests and those that run alone kept to
the limits before it (W-133; `queue.rs`: a UI entry of the check script
following that gate), the node
with the
most room in its scarcer resource first, UI entries spread evenly, the
tests only this machine can run first here, reruns alone on idle nodes
first and a busy node held for a rerun that waits, a long entry kept off
a busy machine of the run with a node held for it, a node held for a long
entry that no node takes, none idle or too small, at most half of them;
`schedule.rs`: a rerun alone on its host only, long entries ahead of the
lane and within it, the lane leaving a long entry its claim on memory;
`queue.rs`: the same long entry through the queue, a node held for a long
entry across a check's clients and the newer checks, the older checks
first, `cli.f3d_edit_reported` of mitcad#4946 waiting for a full node
through the queue, calm or busy here, and going there once it has room),
a run with the switch off
against one without a cluster (`tests/runs/cluster_off.rs`), and runs with
two fake nodes (`tests/runs/cluster_nodes.rs`: loopback addresses with fake
agents on `MITCAD_CLUSTER_AGENT_PORT` and a fake `ssh` that runs the
node's command here): the nodes first, everything here when the nodes'
processors are full, the UI entries two on each node, the old order
by `MITCAD_CLUSTER_LOCAL_FIRST`, and a node left out while it runs tests
with the other node never idle (its processors full): the tests back from
it run here and the run finishes (mitcad#3517; the run is killed and the
test fails after 180 s instead of hanging).

## A check's heavy steps on nodes

The Linux check's heavy steps ran on the machine of the check while its
tests went to the nodes: when a build ended, the whole workspace's clippy,
the crates' test build and its tests, the corpus run and the UI tests all
started there at once, beside the other check slot's build, and
systemd-oomd killed whole checks (mitcad#2995). With the cluster switched
on (`MITCAD_CLUSTER` and its `enabled`, as above) the check script runs
these steps on the nodes, each on a node of its own:

| Step | Where |
|---|---|
| configure (with vcpkg's install), the runner's own target first (none with a pinned pipeline's `MITCAD_TESTRUN_BIN`) | here |
| build (`cmake --build --preset dev`) | a node |
| fmt, deps, guide, root-compile | here (light) |
| clippy (its own target folder) | a node; through `MITCAD_NODE_STEP` instead when that names a script (the check pipeline's own placement) |
| the crates' test build beside the build step (`core.cargo_build`, `core.cargo_build_release`) | a node |
| the ctest step's runner (its tests by the rules above, through the queue) | here |
| the corpus run (its runner with the corpus tests) | a node |
| the UI step (its tests by the rules above) | here |

`mitcad-testrun --step-on-node --log FILE -- COMMAND...` (`src/step_node.rs`)
runs one step:

- **Which node.** Each listed node's agent is asked once; a node with less
  than `--node-least` (13G) available, or whose agent does not answer, is
  left out. Of the others the least loaded (the agent's CPU load) takes the
  step, of equal loads the one with the most memory available, then the
  first listed, unless another step holds it: a step holds its node's lock
  (`flock` of `<cluster>/locks/<node>.lock`, taken without waiting, held
  until the step ends), so a node runs one heavy step at a time, of any
  check on this machine. A node the check's UI tests have beside its ctest
  step (`--no-node`, above) takes no step.
- **On the node.** As a test on a node (above): `ssh <node> <runner>
  --node-exec`, the step in this folder over the shared file system, its
  output into FILE, in a systemd scope with `MemoryMax`: `--node-memory`,
  else the node's memory less `--node-reserve` (`cluster::node_cap`). The
  environment is this one (the `MITCAD_*` corpus variables, `CCACHE_*`,
  `CARGO_BUILD_JOBS` and the rest, without this session's own) with what
  makes the step run there as here: `DISTCC_HOSTS` (this machine's, else
  its distcc hosts file) with the node's own entry as `localhost` (with that
  entry's job limit; `localhost` first when the node is not listed, and
  this machine's `localhost` left out), `CCACHE_DIR` and `CCACHE_MAXSIZE` as
  `ccache -k` gives them here when they are not set (a node's home folder
  is its own, its ccache's default size would trim the shared cache; the
  folder with its links resolved), and cargo's jobs at most one per
  `MITCAD_CARGO_JOB_MIB` (3 GiB) of the memory limit.
- **The answer.** The step's exit status; 75 when it did not run on a node
  or must run again: the cluster's folder not named or its switch off, no
  free node, ssh that cannot start, the node lost (ssh 255, no answer:
  `remote::parse_reply`) or the step killed there for memory. The reason is
  on the standard error (`mitcad-testrun --step-on-node: no free node
  (...): it runs here`); the check script prints it as the step's line and
  runs the step here as before. A command whose own status is 75 runs here
  again too.
- **The check script** (`--node-steps auto`, `MITCAD_CHECK_NODE_STEPS`):
  builds this checkout's runner first when the switch is on (an older
  build's runner would be replaced by the build step under the steps it
  runs; without it the build and the crates' test build run here), then
  starts each of the four steps through it; the steps' logs
  (`check-logs/build.log`, `clippy.log`, `cargo-tests.log`, `corpus.log`),
  the corpus run's `build/dev/testrun/corpus/` and the rows stay where they
  are, so check-summary, recheck and the early send-back read them
  unchanged; each step's lines in `check-logs/<step>.node-step.log`.
- **The corpus run on a node**: its runner there runs every corpus test on
  that node (`--no-cluster --no-queue`: the queue's socket is this
  machine's, and the node is its "here"), within the node's free memory,
  with the nodes' profiles (`MITCAD_NODE_TEST_PROFILES`, else
  `state/node-test-profiles.json` in the cluster's folder, started as a copy
  of this machine's, since a node's home folder is its own). The tests'
  scopes are the runner's own, beside the step's scope, each with its
  limit, as on this machine. It takes a node with 10G available
  (`--node-least`, the check script's `MITCAD_CORPUS_NODE_LEAST`), not the
  13G of the other steps, and its runner keeps a reserve of 2G there
  (`--memory-reserve`, `MITCAD_CORPUS_RESERVE` for the tests' children;
  `MITCAD_CORPUS_NODE_RESERVE`), not the tenth of this machine's memory
  that the check keeps here (mitcad#4615). In the nodes' profiles of
  13.12.2026 the step's 15 tests peaked at 8.1 GiB together at the most
  (the sum of each test's largest peak; its largest file 1.6 GiB, a UI test
  on a node at most 0.8 GiB): 10G runs them all at once beside the 2G
  reserve, and takes a node that runs a few UI tests too. A node a remote
  rustc has booked memory on (`mem.reserved_unused`, up to 13 GB) does not
  take it. With 13G every check printed `corpus: no free node`: a node of
  15.7 GiB had 12.9 to 13.7 GiB available even idle and with its temporary
  folder clean ([below](#temporary-folders)).
- **The corpus run's node through the queue (mitcad#4759).** With 10G the
  checks still printed `corpus: no free node` (bundle-dev-862: 8.3 to 8.5
  GiB available on each node, one with 4.3 GiB and one with none): the
  corpus step starts after the build, beside the ctest step and the UI
  tests, which go through the queue, and the queue had filled every node
  to its budget before the step asked; the step asked once and ran on the
  machine of the check, where it is the longest step (25 minutes). Now:
  - **Its need, from the profiles.** All of its tests at once is not what
    the step needs: its runner fits them into the memory it has, and its
    longest tests set its time. `mitcad-testrun --memory-need` (with the
    step's selection and the nodes' profiles; a dry run) prints what the
    selected tests need on one host to end as early as with all of them at
    once (`step_node::need`: the smallest budget, in steps of 64 MiB from
    the largest test's prediction, at which they end within their longest
    test's time when started longest first, each as soon as it fits beside
    those running, `step_node::makespan`), with the runner's own process
    (256 MiB, as a corpus test's parent is counted); the bytes alone on its
    last line. By the nodes' profiles of 2.12.2026 that is 3.35 GiB for the
    tests (the largest 2.35 GiB, the longest 947 s), 3.6 GiB with the
    runner, against 10 GiB all at once. The check script
    (`corpus_node_least`) gives the step that need beside the node's reserve
    as `--node-least` (5.6G by those profiles), and its line with the
    step's; `MITCAD_CORPUS_NODE_LEAST` fixes the floor instead, and from a
    runner without `--memory-need` it stays 10G.
  - **A node held for it.** With the check's tests through the queue
    (`--queue`) the step is a client of the queue (`corpus-step`, in its
    check) with one entry only a node runs (`Entry::node_only`), its claim
    `--node-least` less `--node-reserve` (at most what the largest node may
    give, less that reserve: the floor below). The queue holds a node for it as for a long entry
    (`World::hold_for_long`: the first node that takes it now, else the one
    whose running tests free the room once they end, `cluster::drain_for`):
    that node takes no new entry of its check or of a newer check until it
    has the room, the other nodes keep taking the check's tests and UI
    entries. Its client is placed first within its check (`corpus-step`
    before `ctest` and `ui`). It never starts on the machine of the runs
    (`World::place_client`). Once it is given a node, the step takes that
    node's lock as above (a node whose lock another step holds is left out
    of its question) and runs there; while it runs it tells the queue so
    every 30 s, and the queue keeps its whole claim out of that node's
    budget for the other entries (less what the step tells it has grown
    into, `World::node_host`): its runner takes its tests' memory over its
    run, long after a reading would show it. At its end it tells the queue
    it is done. A queue that answers with the machine of the runs (built
    before mitcad#4759, without `node_only`) is left: the nodes' agents
    decide as above. So the queue's program must be this runner's
    (`--queue-install`, [below](#one-queue-for-the-cluster)) for the hold.
  - **A bounded wait.** `--node-wait SECONDS` (the check script's
    `MITCAD_CORPUS_NODE_WAIT`, 300 s; the other steps 0): when no node takes
    the step now, it says so once (`no free node now (...): it waits for one
    up to 300 s`), asks the queue every second (the agents every 5 s
    without one), and runs here only when none took it within the wait
    (`no free node within 300 s (...): it runs here`, with the nodes'
    readings). Its line on a node says `given by the test queue` and how
    long it waited. The check's total time does not grow: the corpus step
    on a node took 950 s at most by those profiles against 1500 s here,
    the UI tests beside it take 1100 to 1400 s, and the held node is one;
    the queue holds at most half of the nodes for long entries.
  - The check script passes `--node-wait` and `--queue` (and asks
    `--memory-need`) only to a runner that has them (`NODE_WAITS`, from its
    `--help`); an older pinned runner runs the step as before.
- **What the node's corpus run was promised (mitcad#4759, second round).**
  bundle-dev-866, the first check with the above, ran its corpus step on a
  node, and f3d.corpus_designs failed: two designs that imported in full in
  the check before (on the machine of the check) aborted on failed
  allocations at 2.7 and 3.2 GiB. Nothing else had taken the node's
  memory: each design's trace says `of 4.0 GiB (data limit)`, the
  children's own limit on committed memory (RLIMIT_DATA, its peak's
  history times `--limit-factor`, at least that test's 4 GiB floor in
  `tools/cli/f3d-designs.cmake`). Two causes:
  - **The nodes' profiles were twelve days old for the corpus tests.** The
    node's runner reads the nodes' profiles (`NODE_PROFILES`), which learn
    only while the corpus runs on a node: their runs of the design test
    were of 1 and 2 December (1.6 GiB, 440 s) and its largest design peak
    1.6 GiB, where this machine's profiles had 3.6 GiB (4.2 GiB and 1300 s
    for the test). So its children got 4 GiB instead of 7.3 GiB, and the
    step claimed 4.4 GiB of its node. Now the runner reads a second
    profile file beside its own, `--profiles-also FILE` (read only): for
    each selected test the newer of the two counts (`profile::fresher`:
    each corpus file's newest run, and the runs of both in the order they
    started, as if one file had recorded them: the newest `KEPT_RUNS`, the
    short ones apart ([the profile file](#the-profile-file)). Once a
    file has had ten runs that are the test's length, older runs than the
    first of them (its `since`) count no more, however long they were; fewer
    short ones do not replace a long run), and it prints how many tests had
    newer runs or files there. The check script copies this machine's
    profiles into the step's folder (`profiles-here.json`, which the node
    shares; it does not share this machine's home folder) and passes it to
    the memory need and to the run on the node (`corpus_profiles_also`,
    only to a runner whose `--help` names the option, `PROFILES_ALSO`).
    The run still records into the nodes' profiles alone.
  - **The queue's program was built before mitcad#4054.** It read the
    step's entry without `node_only` (a field it does not know reads as
    nothing): it gave nodes by its own rules, with 7.3, 4.6 and 0 GiB
    available for claims of 4.4 to 6.8 GiB in that check and the next
    two, and held nothing on them while the step ran. Each answer of the
    service now names the entry kinds it keeps (`Reply::kinds`,
    `queue::KINDS`: `node_only`); a step's client uses the queue only when
    its answer to the ping names that kind (`Link::keeps`), else it says
    so (`the cluster's test queue holds no node for a step (its program is
    older than mitcad#4759; ...)`) and the nodes' agents decide by the
    memory each has available, within `--node-wait` as above.
    `mitcad-testrun --queue-install` of this runner makes the queue hold
    the node again.
- **One floor for both paths (mitcad#4818).** bundle-dev-877's corpus step
  needed 16.0 GiB by its profiles (30 tests, the largest 3.7 GiB), 18.0
  GiB with the node's reserve. The queue capped its claim at what a node
  may give (13.1 GiB of a node of 15.4 GiB, `cluster::node_cap`), but the
  nodes' readings, which decide without the queue and give the reasons at
  the end of the wait, still asked 18.0 GiB available, more than any
  node's whole memory, so that path could never place the step. Now one
  floor serves both (`step_node::floor`, from the agents' readings of the
  nodes' memory before the step asks): a `--node-least` above what the
  largest node may give is capped at that cap, and the queue's claim at
  that cap less the node's reserve (the cap already leaves the node its
  reserve: cap and reserve together are more than a node ever has
  available). The step then says `its need of 18.0 GiB available is more
  than a node may give (13.1 GiB): it asks for that, ...`; the nodes it
  leaves out say `less than 13.1 GiB`, and a wait that ends here names the
  capped need beside each node's reading (`its need: 18.0 GiB available,
  capped at 13.1 GiB, what a node may give`). A need within the cap (the
  13G of the build steps, the corpus step's need of the profiles of
  2.12.2026) stays as it was. What its runner on the node does with less
  than its need: its free budget (`--memory-budget free`) is the memory
  available there less `--memory-reserve`, at most 85 % of the step's
  scope limit, so it starts fewer tests at once; the corpus tests'
  children at once come from that budget (`corpus::allocate`), while each
  child's own data limit comes from its file's peak history (at most 95 %
  of that limit, `plan_corpus`), not from the budget, so a smaller budget
  means fewer children, never a smaller limit per child (bundle-dev-866's
  failed allocations came from the old profiles above).
- **One writer per target folder.** The check's test slot holds its tree.
  Within a check the steps write different folders (the build's
  `build/dev/cargo`, clippy's, the crates' test build's
  `build/dev/core/cargo-test`), except the crates' test build beside the
  build step and the ctest step's `core.cargo_build`, which finds that
  build done. Here both ran under cargo's lock of the folder; across hosts
  cargo's `flock` does not exclude (a node's NFS client takes it on the
  server as a POSIX lock, which a local `flock` there ignores), so
  `core/cargo-tests.cmake` holds its own lock of the profile's build
  (`file(LOCK)`, a POSIX lock, on `tests-<profile>.tsv.lock`) for the whole
  build: the ctest step's build waits for the node's and then finds it
  done.

What the nodes need for it, beyond what a test needs: the build's tools
(cmake, ninja, the compilers, ccache, distcc, the Rust toolchain through the
shared `~/.cargo` and `~/.rustup`), and the shared folders at the same
paths. Its decisions are tested in `step_node.rs` (the order of the nodes,
distcc's hosts, cargo's jobs, the lock; mitcad#4759: the tests' end within a
budget, a step's need from its tests' predictions, the step as an entry only
a node runs; mitcad#4818: a need above every node's cap capped at it for the
claim and the floor alike, a node selected by the capped floor and the
others left out by it) and with two fake nodes in
`tests/runs/step_node.rs` (the least loaded node, the next step on the other
node while one holds it, too little memory, a need above a node's cap with
its capped floor and its line, a lost node and the switch off:
exit 75; mitcad#4759: a wait for a node that ends here with its reason, a
step that takes the node a queue of the test's own gives it, then tells
the queue it is done, and a step that leaves a queue answering as a build
before mitcad#4759 does and takes the node the agents' readings give). The
newer history of two profile files is tested in `profile.rs`.

### The corpus tests spread over the nodes

The corpus run on one node (above) ran its tests within that node's room,
one node's cores and memory at a time: 900 to 1700 s in December 2026,
while the other nodes took the check's other tests (mitcad#4802). With
`--node-only SECONDS` (a `--schedule` run with `--queue`) a run's tests are
node-only entries of the queue (`Entry::node_only`, as the step's entry of
mitcad#4759) for its first SECONDS (`runner::node_only_now`; a test
predicted at least `NODE_WALL` over the whole run since mitcad#4897,
below): each corpus
test waits for a node of its own, the queue holds one for it as for a long
entry (`World::hold_for_long`, at most half of the nodes at once) and
keeps its whole claim out of that node's budget while it runs, and none
starts on the machine of the runs. So the tests spread over the nodes, the
longest first, and the step takes about its longest test. Past SECONDS the
machine of the runs may take the tests no node took, so that a run never
waits without end; a rerun, a test lost twice and a fixture's test keep
their own placement. A planned corpus test's children are cut to the
smallest node's room (`cluster::smallest_room`: its whole cores at full
speed since mitcad#4938, each child
its measured cores of them since mitcad#4839, and its
`node_cap` for the parent and each child's predicted memory;
`corpus::fit_children`), since the plan is made on the machine of the runs,
whose room is larger than a node's: a test planned past it would fit no
node. On a node its children keep the node's reserve (`test_env`). The
run's placement line says so (`its tests only on nodes for its first N s`).
A queue whose answers do not name the node-only entries among the kinds it
keeps (`Link::keeps`, its program older than mitcad#4759) would read them
as plain entries and start them here: the run leaves it then and places
its own tests by the nodes' readings, as without a queue, and its placement
line says so (`keeps no node-only entries`).

The check script's corpus step does this when the runner has `--node-only`
and the check's tests go through the queue (`corpus_spreads`): its runner
runs here with `--queue --node-only` and `MITCAD_CORPUS_NODE_WAIT` (300 s),
in place of the whole step on one node; `MITCAD_CORPUS_SPREAD=0` keeps the
step on one node. Tested in `queue.rs` (node-only entries that do not fit
one node beside each other go to two, none here, and wait without a node),
`runner.rs` (the seconds), `cluster.rs` and `corpus.rs` (the smallest
node's room and the children within it) and `options.rs`.

**A test no node could take starts here at once (mitcad#4852).** In
bundle-dev-884 to -888 `f3d.corpus_designs.1`, the step's longest test,
never got a node: it started 217 to 486 s into the step, after the
node-only time, here, and ran into its 352 s limit there, so the step ended
with it (842 s in bundle-dev-887). Two causes, read from the runner's
`results.tsv` and the profiles:
- **Its claim was twice its need.** The runner planned it at two children
  (two files) and predicted each child at its largest file's peak (3.2 GiB,
  times the 1.25 margin): 8.3 GiB with the parent, against a measured 3.0
  to 3.3 GiB. The nodes (15.3 GiB, 2 GiB reserve) had 0 to 7.5 GiB
  available while the checks' UI tests and other steps ran there, so no
  node's budget held 8.3 GiB, no node was held for it (`drain_for` asks a
  budget that holds it), and as a node-only entry it waited; the same
  checks' other corpus tests, 4 GiB at most, got nodes. Now a planned test's
  prediction counts its children's files each once: its parent and the
  `children` largest of its files' peaks, each times the margin
  (`corpus::children_memory`; 4.5 GiB for that test), and the smallest
  node's room cuts its children by the same sum (`corpus::fit_children`).
  Each child's memory limit stays its largest file's, which any child may
  import, and the plan of the children over this machine's room
  (`corpus::allocate`) still counts each child at the largest peak.
- **Nothing ended the wait but the node-only time.** A run's node-only
  entry (`Entry::here_if_no_node`, which the runner sets with
  `node_only`; a step's entry of mitcad#4759 does not) that no node could
  take now starts on the machine of the runs at once (`World::strand`): the
  queue holds no node for it, and no node it may use has a budget that
  holds its claim (`World::could_take`: `cluster::may_leave` and the node's
  budget with the queue's entries there counted back, as if they had
  ended, whichever entry holds the node). It then waits for no node here
  either (`Movable::for_a_node` off). A test some node could take keeps
  waiting for it, a node held for it as before. A queue program older than
  this reads the field as false and keeps the old wait.
Tested in `corpus.rs` (the children's memory and the children within the
room) and `queue.rs` (such a test starts here at once, also without any
node, while one a busy node could take waits for that node and a step's
entry never starts here).

### Tests labelled node-only (mitcad#5268)

A ctest labelled `node-only` (one `LABELS node-only` in its
`set_tests_properties`, beside other labels such as `extra-slow`;
`ctest::NODE_ONLY_LABEL`, `TestDef::node_only`) runs only on a cluster
node: in a run with nodes it waits for one over the whole run, whatever its
predicted wall and the load here, and never starts on the machine of the
runs, which compiles the next bundle while a check runs.
`cli.f3d_relationship_contexts` was the first (since mitcad#6053 its checks
are a part of `f3d.corpus_designs`): about 3.3 GiB at its peak, it ran there in 3 of 6 bundle checks and took 432 to 595 s, against 227 to
242 s on a node.
- **Through the queue** (`--queue`) the test is a node-only entry with
  `here_if_no_node` (`runner::waits_for_a_node`), as a run's test under
  `--node-only` is within its seconds, but without their end: the queue
  holds a node for it (`World::hold_for_long`) and keeps it off the machine
  of the runs (`World::place_client`). A queue whose program keeps no
  node-only entries makes the run place its own tests, as under
  `--node-only`, and its placement line says so (`its tests labelled
  node-only`).
- **By the run's own rules** (no queue) its `Movable::for_a_node` is on
  (`Runner::movable_now`): `cluster::here_first` lets it start here only
  when no node's room could hold it (`stays_here`); with this machine first
  (`--local-first`) it is kept from here on the same terms.
- **A test no node could take still runs**: by the strand rule
  (mitcad#4852; through the queue `World::strand`, by the run's own rules
  `stays_here`) it starts here at once, and the run says so in one line,
  `testrun: <name> is labelled node-only but runs on this machine: no node
  could take it (<predicted> predicted, the largest node's room <room>)`.
  The same line names the other reasons a labelled test runs here: it sets
  up or cleans up a fixture, it lost its node twice, it runs alone across
  the hosts (RUN_SERIAL), a rerun no idle node took, or no node of the run
  takes tests (every node left out). A fixture's test, a rerun and a test
  lost twice keep their own placement rules, as under `--node-only`.
- **A UI entry with the label waits too** (mitcad#7279), within its room
  and the node's cap of UI entries as before; its rerun after failing
  beside others still runs only on the machine of the runs. Under
  `--node-only` alone, a UI entry keeps its own placement.
  `app.ui-linux-tutorials-hold` is the first: with the same CPU time (15 to
  20 s) its last three runs on the machine of the runs took 23, 35 and 56 s
  at a load of 0.96 to 0.98, and its runs on nodes 14 to 24 s. The other UI
  entries below 240 s still start there when no node takes them at that
  moment (`cluster::node_wall`).
- **A run without nodes** (no cluster, `--no-cluster`, a developer's
  machine, the Windows and macOS runs) runs it as any other test, and says
  nothing of it. With nodes the run's first lines name the labelled tests
  (`Node-only (node-only): <names>: …`).
- **A fixture's setup or cleanup with the label** goes to a node too since
  mitcad#7329 (`TestDef::keeps_here`; without the label it runs on the
  machine of the run): what it leaves is in the build tree, which the hosts
  share. The parts of `cli.combine_wrapped_ring_sections_reported` that the
  others need are the first: 28 to 114 s there with the same CPU time.
  Its part `join-Body16-Body1`, no fixture's setup, has the label too
  (mitcad#7337): by `cluster::for_a_node` such a test still starts there
  while that machine is calm and no node takes it, and in bundle-dev-1333
  it took 131 s so, against 49 s on a node in the check before.

The wait has no time limit: a labelled test some node could take waits
until one does, so it belongs only to tests whose time on the machine of
the runs costs the check more than the wait. Tested in `ctest.rs` (the
label), `runner.rs` (which tests wait, and the line) and the run test
`cluster_nodes.rs` (with both nodes' processors full the other tests run
here and the labelled one waits until a node is calm; with nodes too small
for it it runs here at once with its one line).

**`cli.f3d_edit_reported` and `cli.f3d_mirrored_assembly` (mitcad#4946).**
Both carry the label since the queue kept starting them on the machine of
the runs: in bundle-dev-975 to -996 `cli.f3d_edit_reported` ran there in 16
of 22 checks at 312 to 418 s (over 5 minutes in all of them), against 162
to 285 s on a node, and `cli.f3d_mirrored_assembly` in 9 of 21 at 244 to
333 s, against 112 to 154 s. `NODE_WALL` (mitcad#4906) would keep them off
that machine too, but it is a placement rule of the queue's program, and
the queue runs the confirmed pin's runner, which did not have it (**A pin
on trial does not reach the queue**, below). The label travels with the
check's own runner instead: its entries are node-only entries with
`here_if_no_node`, which the queue keeps since mitcad#4759, so a check on
a pin with mitcad#5268 places them on a node whatever rules the queue's
program has. `cli.f3d_relationship_contexts` showed it: on nodes in all
of bundle-dev-993 to -996 (213 to 234 s) under the same old queue.

**A dealt part is planned by its own files (mitcad#4852, second round).**
In bundle-dev-954b to -965, with the two changes above on the queue,
`f3d.corpus_designs.1` got a node but started 105 to 279 s into the step,
and `f3d.corpus_designs.7` ran here in every check, starting at 337 to
2194 s (mostly 1100 to 1300 s), and ended the step (670 to 2402 s). The
runner's `results.tsv` showed why: part 7 (10 designs, measured 2.7 to
3.0 GiB and 120 to 205 s) was predicted at 9.9 GiB and 886 s, part 8 at
7.6 GiB and 1078 s, parts 3 to 5 at 660 to 690 s, part 1 at 6.3 GiB and
268 s. The f3d designs are dealt to the eight parts by their rows'
known-good times (`f3d_design_deal`), which change with the bundles, and a
part's profile keeps every file it ever ran for 60 days
(`corpus::FILE_AGE`): part 7 had 54 files, nearly the whole corpus, and its
demand summed and maxed them all (a 5 GiB design another part runs now).
No node's budget held 9.9 GiB, so the queue started it here at once
(`World::strand`), where it waited for this machine's memory until the
check's other steps left it some; and the other parts' raised walls ranked
them above part 1, the longest, which besides claimed 6.3 GiB (a 1.6 GiB
design of an older deal) that few nodes had. Now a test that declares its
files (`MITCAD_CORPUS_COUNT`) is planned by its files now
(`corpus::current`): those of its newest runs, a whole run at a time (a
run's rows share their time), newest first, until they are at least the
declared count. Its demand, its peaks (`corpus::children_memory`) and its
children's cores (`corpus::child_cores`, whose CPU time per file second
was read over every file) come from them, and its walls are its own. The
profile and the table handed to the test keep every file, as before.
Read against the profiles after bundle-dev-968 (parts of 2, 5, 8, 9 and
four of 10 designs): the parts' two children's claims become 4.1, 2.2,
3.1, 2.2, 5.1, 5.1, 9.9 and 2.6 GiB (from 5.2 to 9.9 GiB) and their work
206, 192, 195, 239, 304, 211, 621 and 394 s (from 480 to 2363 s), so part
1 and part 7 rank first. Part 7's deal holds the corpus's largest design
(5.1 GiB, 180 s, a timed-out newest run that took 5.3 GiB) now, so its
claim stays what its own two largest designs take; the other parts'
lower claims leave the nodes' budgets room for it. Tested in `corpus.rs`
(a part's newest run, a newest run cut short, a run with more rows than
designs, no count).

**A dealt part is planned by the designs it names (mitcad#4852, third
round).** bundle-dev-992 still started `f3d.corpus_designs.1` at 217.8 s
and its corpus step took 737 s, but its check ran the pinned runner
5af19fd3b2, which the change above reached only with publish-dev-992,
after the check: the runner's `results.tsv` planned the parts by every
file of their profiles, parts 2 to 8 at 947 to 1302 s (they took 134 to
311 s) and part 1 at 535 s and 8.5 GiB (344 s, 2.3 GiB), the lowest rank
of the eight. So the queue held its nodes for the others first. The step's
end was part 3, started at 602 s. Read with `corpus::current` against the
profiles of that evening, part 1 plans at 333 s (its long design) and
ranks above the other parts (185 to 307 s), with `iam.corpus` (564 s)
the only test above it. Two gaps were left, which the part's own newest
runs cannot close: a part whose newest run recorded fewer designs than
it has is read with the run before it, whole (parts 3 and 6, of 11
designs, with 18 and 19 files, some of older deals), and after the rows
have dealt the designs again (they did in several bundles of 16.12.2026)
a part's newest run is its previous deal until it has run once more. Now
each part also names its designs' ids in its `ENVIRONMENT`
(`MITCAD_CORPUS_KEYS=<id>,…`, `tools/cli/CMakeLists.txt`), and the runner
plans it by exactly those (`corpus::dealt`): each design's newest run over
the dealt parts' profiles of the run (`corpus::newest`), so that a design
dealt to it from another part brings its run there. A part with a design
no part has run yet is read by its newest runs as before. Tested in
`corpus.rs` (the keys read, a design from another part, a design without
a run).

### A part's runs of two deals

In the bundle checks of 27.12.2026 `f3d.corpus_designs.10` took 38 to 46 s
instead of 25 s (mitcad#7462), with the same designs and the same CPU
time. The rows of some of that day's bundles took seven designs out of the
parts and gave one a test of its own, which dealt the others anew: the
part had 119 s of check time in some checks (140 to 180 s of CPU time)
and 101 s in others (45 to 55 s of it), in turn. Its
files were read by the designs it names, but its children's cores were
still its runs' CPU time over the seconds of its newest run's files. After
a run of the light deal, the runs of the other read as 7 to 8 cores a
child instead of about 3. No node had room for two such children, so the
part was planned one child (`predicted_cores` 6.97 and 8.0), and:

- `f3d-designs.cmake` told `MITCAD_CORPUS_JOBS=1` checked the designs one
  after another in its own process, without the part's own deadline;
- so no design was recorded, `corpus::one_process` took the part for a
  test that no longer imports in children and dropped all its files, and
  the next run was planned without a history.

Now a run keeps the seconds of its own children (`Run::child_seconds`),
and its cores a child are its CPU time over those, whatever deal it had. A
run cut short keeps none; one that was told to take a file at a time and
recorded none keeps its wall time. A run of one child at a time no longer
drops the files, and a part gives its designs to `mitcad_run_parallel` with
one job too. Tested in `corpus.rs` (runs of two deals, what a run keeps, a
run of one job) and in `cli.f3d_design_rows` (a part with one job).

## One queue for the cluster

Each check's runs scheduled their own tests, and the cluster's nodes still
idled during checks (mitcad#2906): the check script handed the runner the
ctests first and its UI tests only after that step; no Rust test started
before the whole cargo test build had ended; and the two check slots ran a
runner each, which saw the other only as load on the nodes, so the ready
tests of one check never filled the nodes the other left idle. The queue
(`src/queue.rs`) is one decision over all of them.

- **The service.** `mitcad-testrun --serve` runs on the machine of the
  runs as a user service, on a Unix socket (`--queue-socket`, else
  `MITCAD_TEST_QUEUE`, else `~/.cache/mitcad/mitcad-testrun-queue.sock`).
  It asks the nodes' agents itself (the cluster's folder: `--cluster`, else
  `MITCAD_CLUSTER`, its switch and `nodes.txt` read again every 30 s) and
  answers one request at a time, so that every decision sees the one
  before it. A user unit, for example
  `~/.config/systemd/user/mitcad-testrun-queue.service` with
  `ExecStart=<a copy of the runner> --serve --cluster <the cluster's
  folder>` and `Restart=always`, started with `systemctl --user enable
  --now mitcad-testrun-queue`; a copy, so that a build does not replace the
  running program (it is replaced on purpose by `--queue-install`, below).
  `--queue-ping` prints its line (`the test queue (format 1, rules
  3f2a9c01b7de): 2 checks, 3 clients, 41 entries waiting, 57 running`),
  or exits 3 when it does not answer.
- **Its program and its rules (mitcad#4054).** The service decides where
  and when every entry of a queued check starts, by the rules built into
  its own program (`queue.rs`, `schedule.rs`, `cluster.rs`,
  `concurrency.rs` and, since mitcad#4938, `processor.rs`), whatever
  runner the check uses. bundle-dev-695 and
  -696 ran the runner of mitcad#4038 through a service copied on 1.12.2026,
  before every queue change since (mitcad#2965, mitcad#2984, the compile
  scopes' reservation, mitcad#3963, mitcad#4038): their long entries still
  started three minutes after the compile gate, when the priority lane had
  drained, and nothing told so. Now:
  - Every answer names the service's build of the placement rules
    (`rules_id`: the first 12 hex digits of the SHA-256 of those
    sources, `queue::RULE_SOURCES`) and its program. A run whose queue has other rules than its
    own says so in its head and its report, below its placement line
    (`Placement: the cluster's test queue decides by other placement rules
    (rules …, or a build from before mitcad#4054, which names none) than
    this runner's (rules …): …`); so does `--queue-ping`, on a second line.
  - `mitcad-testrun --queue-install` installs the runner it is run from as
    the queue's program: the one the service's answer names, else
    `--queue-program FILE` (a service from before mitcad#4054 names none).
    It copies the runner to a file beside the program and renames that
    over it, so the running service keeps its own program and nothing
    sees half of one; when the program already is that runner it does
    nothing.
  - The service notices its program replaced (its size, time or file
    changed; checked every second) and ends once no check asks it: no
    client of a running check loses its queue. Its user service
    (`Restart=always`) starts the new program at once. A client whose
    connection the socket does not take tries again for 5 s
    (`CONNECT_GRACE`) before it places its own tests, so a client asking in
    that moment waits for the new service. A service just started places
    nothing for its first 10 s (`WARM_UP`) while a node has no reading of
    its agent yet; without one a node takes nothing, and the ready entries
    would all start on the machine of the runs.
  - So a new runner reaches the queue by one command, from the pinned
    runner whenever the pin changes: `<pinned runner> --queue-install`.
    Once, for the service of 1.12.2026, which does not watch its program:
    `--queue-program <its program>` and then a restart of its user service
    between checks.
  - **The queue follows the pin by itself (mitcad#4801).** On 14.12.2026
    the queue still ran the copy of 1.12.2026 ("a build from before
    mitcad#4054") while the pinned runner had moved on for days: nobody
    had run the command above. The check pipeline's pin tool now runs it
    whenever a pin is set, confirmed or rolled back, and at every check's
    start (so a step it had to put off happens then): it installs the
    current pin's runner with `--queue-install --queue-program <the
    unit's program>`, then asks the queue with that runner's
    `--queue-ping`. No second line: the queue runs the pin's rules. A
    service from mitcad#4054 on with other rules starts the pin's runner
    itself once no check asks it. An older one, which does not watch its
    program, is restarted (`systemctl --user restart
    mitcad-testrun-queue`) when its line says `0 checks`, else at a later
    call. Every install, restart and wait is logged with its time (the
    pin's queue log beside its state file) and printed into the log of
    the check that started it.
  - **A pin on trial does not reach the queue (mitcad#4946).** The pin
    tool installs the confirmed pin's runner, not one on trial; a pin on
    trial becomes the confirmed pin only when a check on it passes. So a
    change of the placement rules places nothing until then, though the
    checks run its runner: bundle-dev-975 to -978 ran a pin with
    mitcad#4906's `NODE_WALL` on trial while the queue placed their
    entries by the confirmed pin's rules (59bbe2b3fd08 against the
    trial's 63431a5e4e9b), and `cli.f3d_edit_reported` started on the
    machine of the runs in all four, which read as that rule's result.
    The check script now writes the ping's second line into the check's
    log beside its queue line (`== Placement: the cluster's test queue
    decides by other placement rules (rules …) than this runner's (rules
    …): …`), so the log of such a check says that its tests were placed
    by other rules than its runner's.
- **Its clients.** A scheduled run with `--queue` (the check script's
  ctest and corpus steps) and the check script's UI step
  (`--queue-ui FILE`) ask it at each decision: their ready entries (each
  with its prediction, rank, lane, UI room, locks and what keeps it from a
  node) and those running with their host, the nodes their own probe found
  and their rules (budget, reserve, CPU gate, UI entries at once, tests at
  once). It answers which entries start now and where; the client starts
  them itself, with its own logs, timeouts, memory limits, fixtures,
  reruns and lost nodes, so a check writes the same files as without the
  queue (`results.tsv`, `status.txt`, `report.txt`, the logs; the report
  adds the line `Placement: through the cluster's test queue (...), as
  ctest of the check ...`). A client belongs to a check
  (`MITCAD_QUEUE_CHECK`, `MITCAD_QUEUE_SINCE` or `--queue-check`,
  `--queue-since`; the check script sets them for its steps; a run without
  them is a check of its own, by its build tree, from its start) and is
  given up when its process has ended (`--queue-pid`, else the runner's
  own) or it has not asked for 15 minutes; a run says `done` at its end.
- **UI entries and a busy machine of the runs (mitcad#7341).** The
  service measures the load of its own machine every 5 s (`LOAD_EVERY`,
  `Service::load`). A UI entry waits for a node while that machine's busy
  threads, whoever keeps them busy, with the predicted cores of what was
  placed there in the last 10 s and the entry's own, would pass its whole
  cores (16 on a machine of 16 cores and 32 threads), and one of the
  client's nodes could take it (`World::waits_while_busy`). An entry only this
  machine runs, a UI rerun, a client without a node, and an entry an idle
  node refuses start here as before; the UI entries at once
  (`MITCAD_UI_JOBS`) and the rooms are unchanged. Until then the check
  script's UI step said the load was 0 (it asks through a process of its
  own each time, with no earlier sample), so UI entries started here up to
  the cap beside builds and other jobs. Of some 8500 UI runs here from
  30.11. to 27.12.2026 five of six ran with over 90 % of the threads busy,
  at 2.1 times the same test's median on the nodes; below half of them busy
  they took the nodes' time, at 50 to 60 % 1.1 times it. Which tests that
  hit was chance, and the timing alarm found 19 slower at once.
- **Tests of a few seconds and timing-sensitive ones, too (mitcad#7469).**
  Once the UI entries and the entries of 10 s or more waited for the nodes,
  the shorter ones took their places here: in the checks from bundle-dev-1330
  to -1333 a third of the tests of 2 to 10 s started on this machine, against
  a tenth in the checks before, at 1.8 to 2.2 times their node time and 1.4 to
  1.6 times the CPU time, and the timing alarm named 12 tests at once. So an
  entry predicted from its own runs at 3 s or more (`BUSY_WALL`) waits by the
  same rule as a UI entry (`World::waits_while_busy`). The shorter ones and
  those without a history still start here: twice their time is a second or
  two, or not known. While this machine has cores free, all start here as
  before.
  A timing-sensitive entry waits while this machine's busy threads are at
  `--sensitive-load` or above. An entry starts on a machine where no entry
  runs whatever its load (`schedule::admit`), and with the others on the
  nodes that was often the case here:
  `cli.f3d_reported_symmetric_extent` started at a load of 0.997 while two
  nodes held such an entry, and took 221 s against 42 to 46 s on a node.
  What only this machine runs (`here-only`, a fixture's setup) starts as
  before; `core.fea_gpu`, one of them, took 82 and 92 s beside those tests
  and 45 to 62 s in ten of the eleven checks before, with about the same CPU
  time.
  A test of a few seconds waits only while a node of the client will take it
  (`cluster::will_take`, mitcad#7512), as from 5 s on (`cluster::WAIT_WALL`,
  above) it waits for such a node on a calm machine too. When no node will
  take it (other work holds the nodes' memory, say) it starts here as before.
  Until then the tests of 5 to 10 s started here in bursts of up to 30
  whenever the load had fallen for a moment: 131 of the 226 of them in one
  check of 27.12.2026, against 17 of the 419 predicted at 10 to 60 s. They
  took two to three times their node time, which is the 10 s more that the
  timing alarm asks for. A run without the queue does not have this rule.
- **The decision.** The clients in the order of their checks' age, the
  oldest first, each placed as its own run would place it
  (`Runner::start_ready`): the nodes first (`cluster::place`, reruns alone
  on idle nodes), then this machine (admission, the first claim on memory,
  `here_first`, the pick), with every client's entries counted on each
  host: a node's budget from its agent less what all the checks run
  there, its threads, its UI entries at once (`MITCAD_UI_JOBS` per host)
  and the rooms; this machine's free budget over all the checks' entries.
  So the older check takes what it can and finishes and publishes first;
  a newer one fills what is left. A place the older check gets is held for
  it until it asks (each client asks at least every half second). An older
  check's first claim on this machine's memory holds the newer checks to
  what leaves it room. Within a check the rules of a run hold across its
  clients (its resource locks, RUN_SERIAL across the hosts); another
  check's entries count on a host by their memory, cores and UI entries,
  and one that runs alone there keeps the host to itself. A check's tests
  at once (`-j`) count only its own.
- **The rules of #2886, as rules of the queue.** UI entries and
  timing-sensitive tests never share a node: a node running UI entries
  takes no timing-sensitive test, a node running one takes no UI entry
  (`geometry.port.0007` got 8.5 s of CPU in 12.3 s beside a dozen UI tests
  on a node, bundle-dev-205). A UI rerun (after failing among the others)
  runs only on the machine of the runs. The fixed split of the nodes
  between the UI tests and the runner (`--no-node`) is not used with the
  queue.
- **Entries sensitive to load on the nodes (mitcad#2953).** Until then a
  UI entry whose room was below the cap ran only on the machine of the
  runs, and the timed CLI tests (RUN_SERIAL) only there, alone across every
  host, at the end of the check: on 1.12.2026 twenty such entries waited
  while all nine nodes ran nothing. Now:
  - A UI entry with a room goes to a node that then holds at most its room
    of UI entries, itself counted (one fewer beside it than its room allows
    on the machine of the runs, where the room was mostly learnt); the UI
    entries placed beside it later keep its room as on any host
    (`concurrency::admits`), so that a run on a node can have its whole
    room beside it and the room can rise. (A room of 0: below.)
  - A UI entry whose room is 0 (mitcad#2965; `ui-command-walk`) is never
    started among other UI entries. Until then it stayed on the machine of
    the runs beside the check's tests and corpus, and when it failed there
    the step that runs the failed UI entries again ran it once more, alone
    at the end, while the nodes idled. Now its client places it before its
    other entries, on a node with no UI entry and no timing-sensitive entry
    running (plain tests may run there); its room keeps every other UI
    entry off that node while it runs, and the UI entry keeps the
    timing-sensitive ones off. While every node it may use has one, the
    node with the fewest UI and timing-sensitive entries (then the fewest
    entries) is held for it: that node takes nothing else, of any check,
    until the entry has started there, so that the older checks and its own
    check's test runs, placed before it, neither fill the free nodes first
    nor keep the held one busy. Only a client without a node that could take
    it (none it may use, a fixture, two lost nodes, too large for every
    node) starts it on the machine of the runs, where no other UI entry
    runs. With `--local-first` (the old order) nothing is held: it starts
    on the first host, this machine first, with no other UI entry there. A
    pass is its run: it is not run again.
  - A UI test with the header line `# check-all alone: <why>` (W-141) runs
    with nothing beside it on its host: what it measures, such as the frame
    times of two runs that `ui-motion-relief` compares, any other test there
    changes. The rooms above are learnt from failures; this mark is declared,
    holds from the first run on and over any learnt room, and counts for the
    test's Docked twin too. The check script gives such a test a room of 0
    and sets the last field of its line in `--queue-ui`'s file (`parse_ui`),
    which makes it a timing-sensitive entry that runs alone on its host: it
    starts on a node that runs nothing and is below `--sensitive-load`, that
    node takes nothing else while it runs, and the other hosts go on. While
    it waits, a node is held for it as for any room of 0, but none while two
    nodes hold a timing-sensitive entry: it counts among those two. Without a
    node it runs on the machine of the runs once nothing of the queue runs
    there. Without the queue only the room of 0 holds. Mark a test whose pass
    depends on a frame rate, on times compared with each other or on a limit
    of about a second or less, not one that only bounds a hang. The limit may
    stand in the test's input script (`tools/ui-scripts`) and not in its
    shell script. `ui-compute` and `ui-compute-kernel` do not go through the
    queue: they run alone after the others, and the mark changes nothing for
    them.
  - A timing-sensitive entry (the profile's mark, `--sensitive`, or a timed
    test) goes to a node whose load is below the sensitive threshold
    (`--sensitive-load`, as on any host), and nothing else is placed on
    that node while it runs: no test, no UI entry, of any check.
  - At most two nodes hold a timing-sensitive entry at once, counted over
    all the checks (mitcad#2984, `SENSITIVE_NODES` in `queue.rs`): each one
    keeps a whole node to itself, and on 1.12.2026 four of the nine nodes
    ran one entry each while 982 entries waited. A timing-sensitive entry is
    placed before its client's other entries, on the least loaded node that
    takes it (then the one with fewer entries, then the first listed), so
    that the other entries fill the other nodes; a node is free again as
    soon as its entry ends. While two nodes hold one, a further
    timing-sensitive entry goes to no third node: it waits for one of those
    two, or, when its own runs predict it below 5 s or its time is a guess
    (`cluster::node_wall`) or no node could hold it, starts on the machine of
    the runs when that is calm (below `--sensitive-load` there). Until
    mitcad#7460 every one could start there. Calm is only a moment there at
    the compile gate: `core.model` (28 s on a node) started there in two
    checks in a row, because two other timing-sensitive tests had the two
    nodes, and took 58 and 64 s (`World::sensitive_waits`). The two nodes run
    such tests for 20 to 50 % of a check, so the wait is short. Reruns keep
    their own rule (alone on an idle node), and count among the two.
  - A long entry (predicted 240 s or more, mitcad#4038,
    `World::hold_for_long`) has a node held for it before anything is
    placed: the first node it may use that takes it now, else the one
    `cluster::drain_for` chooses (tests running that free what keeps it
    out, a budget that holds it once they end, the most memory free), at
    most half of the nodes. Its client places it there first, as soon as
    the node takes it; meanwhile the node takes nothing of its check's
    other clients or of the newer checks, while the older checks still go
    first. Held within one client's decision only (`cluster::place`), the
    node was filled by the clients placed before it whenever it freed
    memory: the check's corpus runner goes before its ctest runner. Not for
    a rerun, a UI entry whose room is 0 (held as above), a
    timing-sensitive entry, or a client with `--local-first`.
  - A timed test is a RUN_SERIAL test with the CTest label `timing`
    (`TestDef::timed`; the CLI's recompute, meshing and sketch pattern
    timings): the runner counts it as timing-sensitive and runs it alone on
    its own host, not alone across every host of the run (its RUN_SERIAL
    keeps the processors to itself, not the build tree); plain `ctest -j`
    keeps its RUN_SERIAL.
  - Each `--queue-ui` answer also says, for each running UI entry, how many
    UI entries of every check run beside it on its host
    (`beside<TAB>NAME<TAB>N`); the check script keeps the most for the
    entry's run record, so that its room's update (`update_room`) counts
    what ran beside it on a node or on the machine of the runs, the other
    checks' entries included. A runner with `--queue` takes the same counts
    for its own UI entries (`Reply::beside`).
- **Fallback.** Without the service, with `--no-queue`, a format the
  service does not speak, a socket that does not take the connection
  within 5 s, or a queue that stays busy (below), a
  run places its own tests exactly as before (`Placement: the cluster's
  test queue does not answer (...); this run places its own tests`), also
  from the middle of a run on, but only until the queue answers again
  ([below](#a-late-answer-and-timed-tests-that-wait-for-a-node-mitcad7521));
  the check script's UI step goes on by its own order once the queue has
  not answered for a minute. Windows and macOS have no queue.
- **A busy queue is asked again (mitcad#7560).** A queue that takes the
  connection but not the request, or gives no answer, within 5 s each
  (`Resource temporarily unavailable`) is there, only too busy: on
  28.12.2026 two checks' compiles kept every thread of the machine of the
  runs busy, and one such request made both checks give the queue up for the
  rest of their UI tests. It is asked again after 2, 5, 10, 20 and 40 s
  (`BUSY_PAUSES`), about two minutes in all with the tries themselves, and
  given up after the sixth try; the next answer starts the count anew. The
  one-shot clients (`--queue-ping`, `--queue-ui`, a step that waits for its
  node) wait meanwhile; a run goes on watching its running tests, starts
  nothing and says `testrun: the cluster's test queue is busy (...); it is
  asked again in N s` (`Link::ask_now`). A queue whose socket is gone,
  refuses the connection or closes without an answer is given up as before.
- **For the dashboard.** The service writes its state every second to
  `--queue-state FILE`, else `state/queue.json` in the cluster's folder
  (when it has one), else `queue.json` beside the socket: for each check by
  age its clients, its entries waiting (ready, not placed yet) and
  running, those per host, the first names waiting; for each node its
  entries, threads, available memory and load (`Request::State` gives the
  same). A minute with nodes idle while a check has entries waiting is a
  gap of the queue; without any waiting, the checks had nothing to run.
- **Why a node takes no more tests (W-164, `src/queue/refusal.rs`).** Each
  node in the state has `refusal`, null while it takes what waits or
  nothing waits for it, else what its last decision found: `reason`, a word;
  `tests`, how many waiting tests it refuses for that reason (the reason that
  refuses the most is the node's); `test`, of these the one nearest to its
  start; and that test's figures, `used`, `needs` and `limit`: it starts once
  the first two together are within the third.

  | `reason` | the node | figures |
  |---|---|---|
  | `processor` | is at its CPU gate, or the test's predicted cores pass it | cores; `used` is the higher of the measured load and `booked`, the cores its tests are predicted to use |
  | `memory` | has too little for the test's prediction, also beside the priority lane's share or above the floor of available memory | bytes |
  | `kept` | is kept free for the waiting test `by` | |
  | `beside` | runs the timing-sensitive test `by`, which has it to itself | |
  | `bound` | runs its most tests at once | tests |
  | `ui` | runs its most UI entries at once, or as many as the room of one allows | UI entries |
  | `timing` | is not calm enough for the waiting test, which is timing-sensitive, or has UI entries, or two nodes hold such a test already | cores, where the load refuses it |
  | `alone` | runs a test that runs alone, or the waiting one must | |
  | `lock` | runs a test with the same resource lock | |
  | `promised` | would take the test but for `by`, given to another client that has not asked since and so has not started | |
  | `silent` | does not answer through its agent | |

  `refused_seconds` has for each of these words how many seconds of the last
  ten minutes it stood; a reason stands from one decision to the next. A
  `processor` whose `booked` is far above the node's measured load tells of
  predictions that are too high. The queue's rules do not depend on any of
  this, and the state's format is the same: readers from before pass over the
  two new keys.
- **What an idle node gives** (mitcad#5656, `cluster::idle_cap`). "A node
  could take it" (`cluster::may_leave`, `stays_here`, `here_first`, the
  holds for reruns and long entries) is judged by what the node can give
  once idle: its cap or, where lower, the budget it had while it ran no
  entry of the queue (the smallest available memory such a reading of it
  showed, less the reserve). The service keeps that reading for each node
  for 10 minutes (`IDLE_KEPT`; a reading taken before the node was last
  seen running an entry does not count), and a test predicted above it
  starts on the machine of the runs at once. A node's cap is 85 % of its
  memory (13.6 GiB of 16 GiB), but an idle 16 GiB node reads about 13.3 to
  13.6 GiB available, a budget of 11.3 to 11.6 GiB: a check's last test,
  a rerun predicted 12.2 GiB after its memory limit, waited for an idle
  node that never admitted it. A reading taken while the node's compiles
  reserve room there (the agent's `mem.reserved_unused`) is no idle
  reading (mitcad#5631, below: [Compiles on a node that runs no
  entry](#compiles-on-a-node-that-runs-no-entry-mitcad5631-second-round)).

The decisions are tested as pure functions (`queue.rs`: the older check
first and a newer one filling what is left, a place held for the older
check until it asks, a client whose process ended holding nothing, UI
entries and timing-sensitive tests apart, a UI rerun only here and a UI
entry with a room on a node within it, a timing-sensitive entry on a calm
node to itself, at most two nodes holding one, the UI entries beside each on its host, locks within a
check but not between checks, a check's tests at once counting only its
own, the older check's claim on memory, a rerun back from a lost node
starting here while the other checks keep the nodes busy; mitcad#4054: the
answers naming the service's rules and program, a client's note on other
rules, a service just started waiting for the nodes' readings, the
installed program and its replacement noticed, an entry of nearly five
minutes going ahead of the lane; mitcad#4759: a node held for a check's
step until it has the room while the check's other entries go to the other
nodes, the step's claim kept out of its node's budget while it runs, the
step never on the machine of the runs, and the answers naming the entry
kinds the service keeps; W-133: an older client's request placed as before,
and an older service's answer read as before, both from stored text) and by
two runs
of a build tree at once through a service of the test's own, with the UI
entries' question and a run without an answer (`tests/runs/queue.rs`).

## The crates' tests by crate

The crates' tests (`core/cargo-tests.cmake run|parts <package>`) require
the fixture the cargo test build sets up (`core.cargo_build` and
`core.cargo_build_release`, `core/cargo-tests.cmake build`): one cargo run
of every crate's test binaries, 25 to 33 minutes in a bundle check, and no
Rust test started before all of it had ended (mitcad#2906). Now a crate's
tests start as soon as that crate's test binaries are linked (`src/crates.rs`):

- With `MITCAD_CARGO_MESSAGES` naming a folder, the build writes cargo's
  JSON messages into `<folder>/<debug|release>.json` as cargo prints them.
  The runner gives each such build test of its run a folder of its own
  (`<out>/cargo/<test>/`, emptied when the run starts and again before the
  build test starts), and `--cargo-messages
  DIR` names the folder of a build beside the run (the check script's,
  started with its build step).
- At the start the runner reads the workspace's test targets once (`cargo
  metadata --no-deps` with the build's cargo and manifest: the targets with
  `test` set, without build scripts) and pairs each crate's test with its
  build (the fixture's setup with the same list). While the build has not
  ended it reads the messages files as they grow: once each test target of
  a package has its test binary in a `compiler-artifact` message, it writes
  the package's lines in the form of the build's list into
  `<out>/cargo/<profile>/<package>.tsv` (`  mitcad-model: its test
  binaries are linked; its 1 tests may start before core.cargo_build
  ends`), and the package's tests are ready: their ctest gets the table as
  `MITCAD_CARGO_BINARIES`, which `cargo-tests.cmake run|parts` reads
  instead of the list the build writes at its end.
- The fixture's rules stay: a package whose targets the metadata does not
  name, or that is not complete, waits for the build's end; the documentation tests
  (`core.doctests`) still wait for the whole build and share its lock;
  each test is placed by its own prediction, as before. The run's first
  lines say how many tests start so (`Crates' tests by crate: 120 tests of
  60 crates start as soon as their crate's test binaries are linked`), or
  why none does (the metadata could not be read).
- On a cluster node such a test starts only once the node sees its table
  and its binaries (above, "Cluster nodes", files written a moment ago).
- **Only this run's build counts** (mitcad#3021). The run's own messages
  file is emptied when the run starts, not only when its build test
  starts: the file the check slot's previous run left there named every
  crate complete, the runner read it at its first look while its build test
  still waited for its turn, and each crate's tests started at once with
  the previous check's binaries (five checks in a row ran the test counts
  of the check before; after `cargo clean` `core.model` failed on a
  binary that was not there). A file that cannot be emptied is not read
  (those tests wait for the build's end). The folders of
  `--cargo-messages` are the caller's to empty (the check script does at
  its start). A package whose messages name a binary this machine does
  not see yet is held (`  mitcad-model: its test binaries are linked by
  the messages, but … is not there yet; its tests wait for it`) and looked
  at again at each tick until it is there.
- **After a failed build.** Cargo goes on after a crate that does not
  compile (`cargo build --keep-going`), so one check shows the errors of
  every such crate, and the tests of the crates it linked run
  (`testrun: core.cargo_build did not pass; 40 waiting tests run all the
  same: the build has linked their crates' test binaries`). The runner
  reads the messages once more after the failure, for what was linked last
  or before the run began. Such a test always gets its crate's table: the
  build empties its list when it begins and writes it only when it passed,
  so an earlier build's binaries are never run as this one's. A test of a
  crate that was not linked is not run, and neither is one with another
  setup that failed. The build's own row still fails.

The parsing and the completion are tested in `crates.rs` (the scripts'
commands, package ids, the metadata's test targets, a package complete with
each of its test binaries, a file read as it grows, the files a crate's
test reads, an earlier run's messages emptied, a binary not yet there), the
node's wait for them in `remote.rs` (also for a binary older than the
runner saw it), and runs with a fake build and a fake cargo check that a
crate's test starts before the build has ended, with its table, and only
after this run's build has linked its binary: with an earlier run's
messages and binary left in the run's folder, and with the message before
its binary (`tests/runs/crates_early.rs`). `tests/runs/crates_failed.rs` runs
a build that fails with an earlier build's list left, and the build's own
script with a cargo that fails.

## Tests beside the build step

With the cluster's test queue the check script starts its ctest step right
after the configure, beside its build step (mitcad#2964): in bundle-dev-228's
check no test ran anywhere for the whole C++ build step (527 s) and the
nodes idled, though many crates' test binaries were already linked. The
runner then gets `--build-gate FILE`, the build step's state file
(`check-logs/build.phase`: `running`, then `ok` or `failed`; `src/gate.rs`):

- While the file does not read `ok` (a missing or empty file holds too),
  only the early tests may start: a crate's test (`cargo-tests.cmake
  run|parts <package>`, above) whose crate's test binaries cargo has
  reported linked, of a crate that does not link the C++ bridge, and with
  no variable of its own (ENVIRONMENT) naming a path in the build folder.
  A crate links the bridge when it, or a workspace crate it depends on
  (directly or not; normal, dev and build dependencies alike), is named
  `mitcad-ffi…`, has a `links` key or has a build script (`cargo metadata
  --no-deps`, `crates::bridged`). Every other test, the cargo test builds
  and the documentation tests included, waits: what it runs is made by the
  build step (C++ test programs, the bridge library, `mitcad-cli`, the
  application, generated files), and when in doubt a test waits. The
  early tests are placed like any other, through the queue when it
  answers; this machine's CPU gate and free memory keep them off it while
  the build loads it.
- Once the file reads `ok` (`the build step beside the run has passed at
  …`) every test may start by the usual rules; the wait in a cycle is not
  reported while the gate holds.
- When it reads `failed` the runner stops its running tests (`stopped by
  the runner: the build step beside the run failed`, not kept in their
  profiles), leaves the waiting ones not run (`not started: the build step
  failed`), notes it in `status.txt` and the report (`Stopped early`) and
  ends; the check script gives it 30 seconds before it stops the group
  itself and ends the run as before.
- The run's first lines say it: `Build step beside the run (…): until it has passed …`,
  and the crates' line counts the early tests (`…; 40 of them may start
  before the build step beside the run has passed, the other tests wait for
  it`).

The state's reading and the split are tested in `gate.rs` (the states, the
variables that name the build folder, the bridge rule) and `crates.rs`
(the crates that link the bridge, through the workspace's dependencies),
and two runs of a build tree of their own check that only the linked
crate's test runs while the build step runs, the crate that links native
code, the cargo test build and a test that is no crate's after it has
passed, and that nothing more starts after it failed
(`tests/runs/build_gate.rs`).

## Temporary folders

A node's `/tmp` is a tmpfs: what a test leaves there stays in the node's
memory. On 13.12.2026 each node held 70 000+ entries of finished tests
(`Mitcad-*` of Qt's temporary folders, `mitcad-print-export-*`,
`mitcad-gltf-import-*` and others of the crates' tests), 1.0 to 2.1 GiB
each, and no node had the memory the corpus step asked for (mitcad#4615,
`src/scratch.rs`).

- **A folder per test.** The node's side of a test or step (`--node-exec`,
  which `--on-node` and `--step-on-node` use too) makes a folder of the
  test's own in the node's temporary folder, `mitcad-test-<pid>-<seq>`
  (mode 0700), and gives it to the test as `TMPDIR`, `TMP` and `TEMP` (the
  runner's own `TMPDIR` among the forwarded variables is replaced). When
  the test has ended, however it ended (passed, failed, crashed, or
  stopped because the runner closed its input at its timeout), the folder
  is removed with everything in it, read-only folders a test left
  included. On Linux the runner does the same for each test it starts on
  its own machine (a corpus step's runner on a node therefore gives each
  corpus test a folder of its own inside the step's). A test that writes
  to `/tmp` by its literal path, not through `TMPDIR`, still leaves its
  files there for the sweep. A test that writes and reads many small files
  of its own is quicker there than in the build tree, which a node reaches
  over the network: `repo.ui-fingerprints` puts its trees there since
  mitcad#7336 (it took 51 to 71 s on nodes with 23 to 40 s of CPU time),
  `repo.check-step-order` its cases' files since mitcad#7509 (15 to 40 s on
  nodes with 3 to 5 s of CPU time),
  `ui-edit-in-place-project` its project, remote and clones since
  mitcad#7437 (MitCad flushes each file it writes to disk, over the network
  to the file server: with that busy, one `mitcad-cli project init` took 6 to
  9 s),
  `cli.remote` its git repositories since mitcad#7469 (18 to 93 s on nodes
  with 6 s of CPU time),
  `cli.shell_reported` its unpacked designs since mitcad#7551 (28 s with its
  usual 18 s of CPU time),
  `ui-design-write-guard` its designs and lock files since mitcad#7477
  (7 s, but 16 to 59 s when the file server stalled),
  `ui-slicer-window` its designs, the files it sends and its fake slicers
  since mitcad#7488 (one Save As of 12 s instead of 1.5 s in a stall),
  `app.ui-linux-component-web-scale` and `-scale-2` the browser's profile
  and the log they read while they run since mitcad#7570 (12 s, but 73 to
  142 s in stalls, with 8 to 15 s of CPU time; their logs are copied to
  the build tree at the end),
  and the light checks' tests their fixtures since mitcad#7518
  (`tools/light-checks/lctest.py`; `repo.light-checks-rust-slips`: 104 to
  144 s with 11 to 12 s; `repo.light-checks-cpp-slips`, with some 50
  repositories: 72 to 85 s with 8 s, mitcad#7519;
  `repo.light-checks-slips-merged`: 7 to 84 s with 2 to 6 s, mitcad#7523).
  So does `cli.pneumatic_cylinders_library`, which saves a library of
  designs and opens them again, since mitcad#7524 (33 s with 23 s of CPU
  time in its slow runs), `cli.library_threads`, whose small designs do the
  same, since mitcad#7628 (9 s, but 20 to 52 s in its slow runs, with the same
  8 s of CPU time), `cli.import_solidcraft` the designs it saves since
  mitcad#7870, and `app.ui-linux-tutorials-resume` keeps its git
  repositories and browser profile there since mitcad#7525, as
  `app.ui-linux-tutorials`, `-quit` and `-hold-commit` do since mitcad#7870
  (59, 13 and 34 s, but 90 to 130, 24 to 64 and 62 to 91 s in two stalls, with
  their usual CPU time), and
  `cli.library_every_size` the library it makes since mitcad#7629 (30 s, but
  41 to 46 s with 36 to 40 s of CPU time), and
  `geometry.draw_occt.*` and `geometry.draw_shared.*` their logs and a copy
  of DRAWEXE, which every case loads again, since mitcad#7587 (17 to 124 s
  with 50 s of CPU time on eight cores). The
  `sldprt.corpus.*` tests keep each part's report, outcome and notes there since
  mitcad#7568 (they keep the reports in the build tree as one archive a test), and
  the tutorial lessons' UI tests their source and browser profile since
  mitcad#7504, and MitCad's settings and the projects the lessons make since
  mitcad#7810 (with the file server's disks busy, New Project took 2.8 s and
  Save to Project 1.8 s instead of 0.3 s each).
  `repo.check-timing-alarm` has its histories and git repositories there since
  mitcad#7626 (22 and 36 s with 4 s of CPU time: each check of a fixture's
  history was a commit to a database in the build tree).
  The web browser component's tests `app.ui-linux-component-web`, `-tutorial`,
  `-webgl`, `-update` and `-install` keep the browsing profile, MitCad's
  settings and all their working files there since mitcad#7595
  (`tools/ui_web_work.py`), as the browser and MitCad flush them to disk
  (the first took 36 to 102 s with 25 to 50 s of CPU time); the logs are copied to the build
  tree at the end. The installed component of the last two, over a gigabyte,
  is there as symbolic links to the build's files, not as a copy.
- **Files a test only reads** come over the network whatever its folder: a
  test that reads thousands of the tree's files one after another waits for
  each. `repo.light-checks-crate-reads` and `repo.model-messages` took 15 to
  45 s with 1 to 3 s of CPU time and read 16 at a time since mitcad#7610
  (`read_texts` in `tools/light-checks/lclib.py`).
- **The sweep.** The node's side of a test also sweeps the node's
  temporary folder, at most once an hour (the stamp
  `.mitcad-testrun-sweep` holds the time of the last finished sweep and is
  its lock), in a thread beside the test, so the test does not wait for
  it: an entry named `Mitcad-*` or `mitcad-*` that belongs to this user,
  was last modified at least 6 hours ago, that no running process holds
  (its working folder, an open file or its program beneath the entry, from
  `/proc`) and, for a `mitcad-test-<pid>-*` folder, whose process no
  longer runs, is removed. The compile gate's state
  (`mitcad-compile-gate-*`) is never swept. A sweep cut short when its
  process ends is done again by the next test.
- **UI tests' work folders.** A Linux UI test makes its work folder with
  `mktemp -d "${TMPDIR:-$root/build}/ui-<name>.XXXXXX"`: the node's own
  folder in a check, the build folder in a run by hand. In the build tree each
  design it saves, copies and opens waits whenever the file server stalls: in
  two checks 29 of 245 passed runs with their folder there waited 5 s or
  longer before MitCad started, and none of 34 with it on the node
  (mitcad#7805, which moved some 950 tests; `ui-support-regions` before it:
  23 s, but 68 and 91 s in two stalls, mitcad#7563;
  `ui-drawing-sheet-duplicate`: 14 s, but 52 s in one, mitcad#7802).
  Two kinds of tests stay in the build tree, and say why in the comment right
  above the line that names the folder, which begins with one of

  ```
  # Work folder in the build tree, large files: <why>
  # Work folder in the build tree, read after the run: <why>
  ```

  The first, as the node's folder is in its memory (`ui-dense-dxf-reported`,
  79 MB of unpacked reports and their designs); the second, as that folder is
  removed when the test ends (pictures that a person looks at). The light
  check `ui-work-folders` ([light checks](../light-checks/README.md)) names a
  test that makes its folder there without a reason, and a reason above a
  folder that is no longer there.
  A project or a component library is made in the temporary folder also when
  the pictures stay: `mitcad-cli` flushes each file of theirs to disk, and with
  the file server busy a `library add` took up to 69 s and a `project create`
  15 s (mitcad#7444). That holds too when a shared file the test sources or a
  look script it runs makes the library: the look's pictures go to the log
  folder, its library or project does not (`GRIDFINITY_REVIEW_WORK`,
  `ICON_REVIEW_WORK`, mitcad#7534).
  `ui-trial` splits its files: the programs it hard-links stay beside the build,
  its design and its stand-in AppImages do not (runs lost 12 to 18 s there,
  mitcad#7417).

Tested in `scratch.rs` (a test's folder goes with what it holds, read-only
folders included; which entries the sweep takes; the stamp), in
`remote.rs` (a node's test that passes, fails, crashes or is stopped
leaves no folder) and with two fake nodes in `tests/runs/cluster_nodes.rs`
(after a run, neither the nodes' temporary folder nor this machine's
holds anything, though a test left a folder in its own).

## ctest's own files

ctest writes `Testing/Temporary` in its binary folder on every run:
`LastTest.log`, `CTestCheckpoint.txt` (appended to, then removed) and
`CTestCostData.txt` (written as `.tmp`, then renamed over the old one). With
one ctest per test, every test replaced those files in the build tree, which
the nodes reach over NFS: each replaced file was a new inode with a new open
state at the server, and a CLOSE that failed (tens of thousands a day on a
node) left that state behind while the node kept its lease. On 15.12.2026
the server held about 168 000 such states for the nine nodes, which pinned
the file system's metadata in memory and stalled the nodes' file access
(mitcad#5011).

- **A test folder per test.** Where a test has a temporary folder of its
  own (on a node always, on this machine on Linux; [above](#temporary-folders)),
  its ctest gets a test folder of its own in it, `.ctest`, and runs with
  `--test-dir` pointing there (`ctest::own_test_dir`). The folder holds
  only: a `CTestTestfile.cmake` with `subdirs(<build tree>)`, so ctest reads
  the build tree's tests from there (each test's working folder, number
  and properties are the build tree's), the build tree's
  `DartConfiguration.tcl` with its `BuildDirectory:` line pointing to the
  folder (ctest would otherwise take the build tree as its binary folder
  again; the default `TimeOut:` stays), the test's raised TIMEOUT, as the
  runner keeps the limit itself ([below](#a-time-limit-under-load-w-133)),
  and a `CTestCustom.cmake` that includes the build tree's where it has one.
  ctest's `Testing/` is made there, on the node's local disk, and goes with
  the test's temporary folder.
- **Nothing reads those files.** The runner takes each test's result from
  its own log and its timing from its profiles; a ctest of one test has no
  use for cost data or a checkpoint. The runner's listing of the tests
  (`--show-only`, once a run) still writes `Testing/Temporary/LastTest.log`
  in the build tree. A test folder that cannot be made on a node ends the
  test as the node's error (it runs again elsewhere); on this machine the
  test then runs with the build tree as before.

Tested in `ctest.rs` (the folder's files, the arguments, other commands
left alone), in `remote.rs` (a node's ctest is given the folder, which goes
with the test's temporary folder) and with the fake nodes of `tests/runs/cluster_nodes.rs` (after
a run, on the nodes and here, the build tree holds no cost data or
checkpoint).

## Known limits

- Each test is its own ctest process; where a test has no temporary folder
  of its own (Windows, macOS) parallel ctests of one build tree share its
  `Testing/Temporary` files (`LastTest.log`, `CTestCostData.txt`). The
  results come from each ctest's own output, but a platform that refuses
  the concurrent writes would show it as environment failures in the first
  runs.
- Linux: the peak is the largest working set sampled every 0.1 s, so a
  spike shorter than that is seen only through the largest process's
  `ru_maxrss`; the last 0.1 s before the scope goes is not sampled.
- Windows: the peak is committed memory, which can exceed the working set.

## Left for later (mitcad#790's roadmap)

- Step 1 and 2 are here: measuring as today, and scheduling, first for the
  Windows VM.
- Step 3: Linux `tools/check-all.sh` runs its ctest and corpus steps through
  `--schedule` (ctest -j in a test slot when the runner is not built or
  does not finish), and so does the Linux release build, whose tests are
  `check-all.sh --full`; the check's slice holds the tests' scopes
  ([the check script](../../docs/development.md#the-check-script)).
  macOS uses `tools/test-macos.sh` for merge and release checks (one Aqua
  UI test at a time; initial take-up in serial measure mode).
- Step 4: the tests related to the files a change touches join the
  priority lane (`--changed`, [above](#tests-related-to-a-change));
  `tools/check-all.sh` hands it the files of its diff.
- Step 5: how many UI entries run at once without disturbing each other
  (Windows session 0, Xvfb displays, macOS), learnt from the runs: a
  machine cap per platform and each test's room
  ([above](#ui-entries-at-once)), applied where a machine gives the bound
  (`--ui-max` or `MITCAD_UI_JOBS`); check-all's own Linux UI step can take
  `--ui-cap` and hand its runs over with `--record-ui`. macOS's Aqua UI
  tests hold `macos_desktop`, so they stay one at a time while non-UI
  tests can use the remaining resources.

## Programs the unit tests write (mitcad#5265)

The crate's unit tests run on parallel threads of one process (ctest's
`tools.testrun`), and many of them start child processes. Linux refuses to
start a program that any process holds open for writing (`Text file busy`),
and a child started on another thread holds a copy of each descriptor open
in the process at that moment until it starts its own program. A unit test
that writes a stand-in program and starts it therefore writes it with
`test_program::write_program` (`src/test_program.rs`), which writes the
file from a process of its own and waits for it: the test process never
holds the program open for writing, so no other thread's child can, and
the program starts at once. A test that asks which processes hold its files
(`scratch.rs`'s sweep) writes them with `test_program::write_file`, for the
same reason (mitcad#7040). The integration tests (`tests/`) each run in a
process of their own and may write their programs directly. The runner
itself never writes a program it starts: `--queue-install` copies the
runner for the queue's service, which a later service start runs.

## The last corpus parts on one node (mitcad#5544)

With `f3d.corpus_designs.1` started first (mitcad#4852), the corpus step
still took 696 to 1281 s in bundle-dev-1060 to -1068: it ended with the
last `f3d.corpus_designs` parts, which ran one after another on one node
after every other corpus test had ended (bundle-dev-1068: parts 7, 3, 8
and 5 on node-125 from 172 to 952 s, the other entries done by 339 s;
bundle-dev-1064, its third run: parts 5 and 8 on node-135 from 702 to
1125 s, part 3 on node-106 from 1103 s, the others done by 424 s). Those checks ran the pin
7f91ab3b216a, whose queue rules (8e58b26f6f95) placed them. Read from the
check history and the cluster's activity log (each node's entries and
load every minute):
- **The other nodes were full, not free.** The check's ctest step had
  800 to 2600 entries waiting, and every other node ran 2 to 12 of them
  at 20 to 100 % of its threads (mostly 40 to 60 %). A part books 5.7 to 7.0 cores
  (`predicted_cores`), more than half of what a node's CPU gate lets its
  entries book (0.9 of its 10 whole cores, or of 11.5 for an entry below
  the whole-core rule), so a node takes one only while the rest there
  keeps under 2 to 4 cores busy (`schedule::books_cpu`), which a node of
  that step never does.
- **No node was held for them.** A node is held for a long entry (240 s
  or more) and for a node-only one (`World::hold_for_long`), and the
  corpus run's tests are node-only only within the run's first 300 s
  (`--node-only`). Parts 3 and 5 (170 to 176 s predicted) waited past
  that time: no node drained for them.
- **The node held was the running part's.** A node is held by
  `cluster::drain_for`: of those that could take the entry once their
  tests end, the most memory free. The node of a running part was that
  node, as the part's booked cores kept other entries off it (node-125
  ran that one entry from 09:23 to 09:31 in bundle-dev-1068), so the next
  part waited there for the first to end, while a node of short tests
  would have been free in a minute.

Now:
- **A heavy entry has a node held for it** while it waits for a node
  (`World::heavy`, `HEAVY_SHARE`): an entry that is not a UI entry, of
  `NODE_WALL` (75 s) or more, whose predicted cores are at least half of
  what the CPU gate lets the largest node it may use book (by the cores
  that node counts for it, `schedule::whole_cores`). It is held for as a
  long entry, within the same `cluster::long_holds` (half of the nodes),
  and only while it waits for a node (`Movable::for_a_node`), so a heavy
  entry the machine of the runs may take still starts there. Plain tests
  (1 to 3 cores) and `iam.corpus` (3.8) stay below it.
- **The node held is the one whose entries end first** (`World::drain_node`
  in place of `cluster::drain_for` in the queue): of the nodes that could
  take the entry once their entries end, the one whose running entries,
  of every check, are predicted to end first (`World::frees_in`: their
  predicted walls less the time since the queue placed them), then the
  most memory free, the fewer entries, the first listed. A held node
  takes nothing new, so its time only falls and the hold stays on it from
  one decision to the next.

The run's own rules without a queue (`cluster::place`) keep holding a
node for the long entries only, by the most memory free: a check's tests go
through the queue. Tested in `queue.rs` (two heavy parts past the
node-only time held on the two nodes that free first, not on the running
part's node, which takes a short test; the first part starting once its
node's tests have ended, the other node still held).

## The corpus tests keep no timing mark (mitcad#5631)

With the hold of mitcad#5544 (the pins ddd32850b8c3, 2ecda0b52085 and
ebc261bc6e3a, queue rules 88384e2795cd) the corpus step still took 862 to
1483 s in bundle-dev-1078 to -1082: `f3d.corpus_designs` parts 3, 5 and 8
started 290 to 630 s after the step's other tests had ended. Read from the
check history, the cluster's activity log and the profiles:
- **The three parts were marked timing-sensitive** in the profiles (part
  6 and the others were not). Any failure under load of a test that passed
  before marked it then (until mitcad#7480), and the corpus parts
  fail whenever a bundle changes a design's import (a child that exits
  with an error) or their run's deadline comes; their own children load
  the host past the 70 % that counts as load. Five passes under load
  cleared a mark then, but on the nodes, held to their whole cores, the parts
  ran at a load of 0.3 to 0.4: the marks stayed.
- **A timing-sensitive entry has no node held** (`World::hold_for_long`
  leaves it out), takes only a node below the sensitive load with no UI
  entry (`keep_apart`), and at most two nodes hold one at once
  (`SENSITIVE_NODES`). The check's UI step kept 5 to 12 of its entries on
  every node until it had none left to place: in bundle-dev-1079 all
  three parts started at 1194 s, the moment its last UI entries were
  placed, two on nodes and the third on the machine of the runs; in
  bundle-dev-1080 and -1081 part 3 started on part 8's node as part 8
  ended, the two nodes for such entries being in use.
- **The walls of the UI entries were not known** to the hold's choice:
  the check script reports its running UI entries without one
  (`parse_ui`), so `World::frees_in` counted the nodes full of them as
  free at once.

Now:
- **A corpus test keeps no timing mark** (`profile::keeps_timing_mark`):
  the runner leaves the profile's mark out of its prediction, and its
  record clears it (`profile::save_runs`, the run's corpus tests). A
  corpus part is so a heavy entry as mitcad#5544 meant: a node is held
  for it, the one that frees first, and the UI entries go to the others.
  A test seeded with `--sensitive` or labelled `timing` is unchanged.
- **The queue keeps the wall it placed an entry with** (`Entry::placed_wall`,
  beside the time it placed it): `World::frees_in` counts a running entry
  reported without one by that wall, so the node held is the one whose UI
  entries end first. Nothing else reads it.

Tested in `profile.rs` (a corpus test's record clears its mark and a
failure under load sets none, another test's still does) and `queue.rs`
(three heavy parts held on the three nodes whose UI entries end first by
the walls placed with, the UI entries going to the other three; the first
part starting once its node's UI entries have ended; the parts marked
timing-sensitive holding no node, the UI entries filling every node; the
service keeping the wall it placed an entry with).

## The last tests left start (mitcad#5652)

A check's run hung for hours with nothing running: its last test went
over its memory limit (12.2 GiB) and was set to rerun alone without a
limit, its prediction raised to that limit (`schedule::recorded_peak`).
Through the queue it never started:
- **No node admitted it.** A node could hold it by its cap
  (`cluster::node_cap`: 85 % of 16 GiB), so the machine of the runs left
  it to the nodes (`cluster::here_first`: a rerun a node could take waits
  for an idle node). An idle node's budget is its free memory less its
  reserve (`cluster::node_budget`: about 13.3 less 2 GiB), below the
  prediction, so no node, idle or not, admitted it.
- **Nor would the machine of the runs.** A test that runs alone there
  starts only when no entry of any check runs there
  (`schedule::admit_common`, the other checks' entries counted by
  `Entry::foreign`), and the node held for a rerun is held only from its
  own client: with other checks at work that moment may never come.

Now the run keeps a clock of its own (`Runner::start_last_left`): when
nothing of the run runs on any host and a ready test waits for an empty
host (it runs alone: RUN_SERIAL, a rerun after its memory limit or after
failing beside other UI entries; or it is a rerun that waits for an idle
node), the one ranked highest starts on the machine of the runs once
that has lasted `LAST_WAIT` (60 s), whatever the queue or the run's own
placement says. It runs alone within its run by then (other checks'
entries may run beside it). The run prints one line and the status file
gets an `alone` line: `<test>: waited 60 s for a host to run it alone
with nothing else of the run running; starting it here`. The other
tests keep their placement: they need no empty host, and a test labelled
node-only still waits for a node (a RUN_SERIAL one too since mitcad#7521).

Tested in `runner.rs`: the reported case through `queue::decide` (an
idle node and no other check, and no node with another check's entry on
the machine of the runs, both place nothing) and the run's decisions
after it, which start the rerun at 60 s and end; and the rule's clock
(a test of the run running, or no ready test that waits for an empty
host, stops it; the highest rank first).

## The UI tests' slow steps (mitcad#5740)

Every UI test step over 1 s is logged without a switch (the test driver,
`tools/ui-test-lib.sh` and mitcad-cli:
[docs/development.md](../../docs/development.md#slow-steps-mitcad5740)),
and a test that sources the library prints them at its end, a line each:
`slow step <place> (<seconds> s, <source>): <step>`. `src/slow_steps.rs`
reads them from the tests' logs; a log without them (a wrapper that passes
the application's log through) is read for the driver's own
`TestDriver: slow step <place> (<seconds> s): <step>` lines instead, never
both, so a failed test that printed the application's log gives each step
once.

- `--record-ui FILE` reads the last log of each UI test in FILE
  (`<FILE's folder>/<name>.log`, the check's `check-logs/ui-<name>.log`)
  and writes `ui-slow-steps.tsv` beside FILE; its output gains a line
  `UI steps over 1 s: <n> in <m> tests (<table>)`. The check prints how
  many and the 10 slowest in its own log, and the check history keeps the
  table.
- A run writes `slow-steps.tsv` beside its `results.tsv` from its UI
  entries' logs (`app.ui-*`: the Windows and macOS UI tests).

Both tables have the columns `name`, `source`, `place`, `seconds`, `step`,
slowest first; the source is `TestDriver` (the place `<script>:<line>`, or
`<script>:start` for the application's start), `ui-test-lib` (the
application's start, exit or stop; the place the test script's line) or
`mitcad-cli` (the place the command). Tested in `slow_steps.rs`.

## A crash's backtrace (mitcad#5742)

When a test program, mitcad-cli or the app ends on a signal that dumps
core (SIGSEGV, SIGABRT, SIGBUS, SIGFPE), the check itself leaves the
backtrace of every thread beside the test's log, as
`<log without .log>.crash-<n>.txt` (`check-logs/ui-<name>.crash-<n>.txt`
for a UI test of the check script). gdb reads it from the core dump on
the host where the test ran, here or on the node. Nothing runs again and
nothing is built (`src/crash.rs`).

- Every test the runner starts, and every command of `--on-node`, gets a
  tag of its own in `MITCAD_TEST_CORE_TAG`, which each of its processes
  inherits. A process started with it may dump core: `sys::spawn` raises
  the soft core limit (0 by default) to the hard one before the exec, on
  Linux only.
- Core dumps go where the system's `core_pattern` puts them. With apport,
  that is `/var/lib/apport/coredump`: apport writes a program of no
  package's dump there when the core limit asks for it, owned by the
  user, at most five per user. With a plain pattern, they go into its
  folder, or into the crashed process's working folder for a relative one
  (the test's folders are looked in). Another handler (systemd-coredump)
  is not read.
- After a test that failed and was not stopped, the dumps written since
  it started that hold its tag are its own: `MITCAD_TEST_CORE_TAG=<tag>`
  is in the dumped stack, so another test's crash meanwhile never counts.
  When the test's output names a crash (ctest's `***Exception:`, a
  shell's `Segmentation fault`, the app's `MitCad crashed:`), the dump is
  waited for up to 15 s, since the system writes it after the process has
  ended. Each one is read once it has stopped growing.
- The dump's notes name the program (the mapped file named as the
  process, else the first). `gdb -batch … -ex "thread apply all bt"
  <program> -c <dump>` writes into the file, after a header with the
  program, the dump and the host, within 120 s. Without gdb, the file says
  so. A large program's dump is read by names first, and in full once for
  each kind of crash
  ([the memory of a crash's backtrace](#the-memory-of-a-crashs-backtrace)). A plain pattern's dump is removed once read; apport's stays in
  apport's folder.
- A test here is read in the runner when it ends; a test on a node is
  read by the node's side before it answers, into the log's folder on the
  shared file system. The runner then names each file in the test's
  failure lines (`| the backtrace of every thread at a crash: <file>`,
  `failures.tsv` and the check's summary).
- A UI test that the check script runs on this machine (not through
  `--on-node`) has no runner's tag. `tools/ui-test-lib.sh` then tags it
  itself, raises its core limit, and when it fails calls
  `mitcad-testrun --crash-backtraces --tag TAG --since SECONDS --out
  <check-logs>/ui-<name> --dir DIR --log <app's log>`
  (`ui_keep_backtraces`), which prints each file's place. The runner is
  `MITCAD_TESTRUN_BIN` (a pinned pipeline's), else the build's
  `core/mitcad-testrun`: the first that knows `--crash-backtraces`, since
  a pinned or not yet rebuilt runner may be older; with neither, one note
  line says so.
  `tools/ui-failure-line.py` names the files under the test's failure
  line and in the `backtraces` column of `ui-failures.tsv`, and a rerun
  moves the first run's aside as `ui-<name>.failed.crash-<n>.txt`.
- A deliberate crash of the app (`MITCAD_TEST_CRASH`) makes the process
  non-dumpable first (`app/report/CrashHandler.cpp`), so it writes no dump.

Tested in `src/crash.rs`:
- the handlers of `core_pattern` texts;
- the crash signs in a test's output;
- a dump's notes naming its program;
- only the dumps holding the test's tag count, the tag found across a
  block's end;
- the whole way on the machine of the test: a copy of `sleep`, which no
  package owns, started tagged as a test and ended by SIGSEGV, leaves its
  backtrace with gdb's `#0`. That last test is skipped where the system
  keeps no dump the runner reads.

## The crash self-test (mitcad#5782)

The ctest `repo.crash-backtraces` (`tools/check-crash-backtraces.sh`,
Linux) proves a crash's backtrace the whole way, on this machine and on
the nodes, without waiting for a real test to crash.

- The child is the runner itself: `mitcad-testrun --crash-on-purpose
  segv|abort` (`crash::on_purpose`). It is a program of no package, so
  apport keeps its dump. It starts a second thread, which waits in
  `crash_on_purpose_waiting`, and prints a line that names the signal, so
  that the runner waits for the dump. Then it ends by SIGSEGV in
  `crash_on_purpose_segv` (a write to the first page) or by SIGABRT in
  `crash_on_purpose_abort`.
- It runs in four ways, each with both signals:
  - a ctest here: the runner (`--measure -j 1 --no-cluster`) over a build
    tree of the self-test's own, whose tests are in a subfolder, so each
    runs in its own folder of the tree as a project's ctest does;
  - a UI test here: a test script that sources `tools/ui-test-lib.sh`,
    run from the source tree with `MITCAD_UI_LOG_DIR` and no runner's
    tag, as check-all runs one, whose application is the child;
  - a ctest on each node that `--cluster-nodes` lists: the runner's
    ctest command line through `--on-node`, which the node runs as it
    runs the runner's ssh job (`remote::run_job`);
  - a UI test on each node: the same script through `--on-node`, as
    check-all runs a UI test on a node.
- Each run must leave its own `<log>.crash-<n>.txt` beside its log. The
  file names the program and the signal, and it holds both threads: two
  `Thread` sections, the crashing frame and `crash_on_purpose_waiting`.
  The failure line names it: the runner's `failures.tsv` row, or
  `tools/ui-failure-line.py`'s line as check-all prints it. A ctest on a
  node has its file where the runner names it from, beside the log. Each
  file's path and its crashing frame are printed.
- A run that leaves no file runs once more, since apport takes one crash
  at a time, unless the host's settings explain the miss. Its failure line
  then names the host and what is missing there, from a probe run on that
  host: no gdb, a hard core limit of 0, a dump handler the runner does not
  read, or a plain pattern that cannot write the dump into the crashed
  program's working folder (`core` with `core_uses_pid` 0, where that
  folder holds a folder named `core`).
- A node's missing part fails the self-test. A missing part of this
  machine's (another handler, a hard limit of 0, no gdb: a developer's
  machine) gives a skip line instead. With no node that takes work, one
  note says the node runs were left out.
- `FIXTURES_SETUP` keeps the self-test on the machine of the run (the
  runner sends no fixture's setup to a node). The self-test reaches the
  nodes itself.
- A relative plain pattern (the nodes' `core`) writes the dump into the
  crashed process's working folder. For a ctest, that is its folder in the
  build tree, not the runner's. The runner and the node's side therefore
  also look in the `Working Directory:` folders of the test's `-V` output
  (`crash::working_dirs`).
- A UI test starts in the source tree, which holds the folder `core/`, so
  such a pattern can write no dump of the application there. The runner
  gives every test it starts the folder where it reads the dumps, the
  test's own temporary folder, in `MITCAD_TEST_CORE_DIR`
  (`crash::scratch_vars`, here and on the node's side; empty for a test
  with no temporary folder). Where the pattern cannot write the dump into
  the test's working folder, `tools/ui-test-lib.sh` starts the application
  in that folder (`ui_exec_app`, with the arguments that name files
  relative to the test's folder made absolute). A test the library tags
  itself (check-all on a machine with such a pattern) gets a folder of its
  own in the test's cache folder instead, which `ui_keep_backtraces` passes
  to `--crash-backtraces`. Elsewhere, and under `UI_GDB=1`, the
  application starts in the test's working folder as before. The
  self-test's UI script starts its child with `ui_exec_app` too and prints
  the folder, which a failure line names.

## The long corpus tests stay node-only (mitcad#4897)

From bundle-dev-1096 to -1161 the corpus step took 325 to 615 s in most
checks but 723 to 1589 s in about a quarter of them, mostly checks run with
4 to 7 nodes up. In bundle-dev-1129, -1132, -1136 and -1157 (972 to
1589 s) the step ended with `iam.corpus` (155 to 216 s, 3.2 to 3.8
cores). It started 790 to 1402 s after the corpus runner's start, on a
node, after every other corpus test had ended: in bundle-dev-1132 the
others were done by 567 s and it started at 855 s, in bundle-dev-1136
(with `ifc.corpus`) at 1402 s, the others done by 1230 s. Read from the
check history (each test's start, wall and host) and the runner's
`results.tsv`:
- **Past the node-only seconds it was a plain entry** (`--node-only`,
  `runner::node_only_now`). Predicted at least `NODE_WALL`, it still
  waited for a node (`cluster::for_a_node`, mitcad#4906), so the machine of
  the runs never took it: it ran on a node in every one of those checks,
  in three of them while that machine took the corpus run's shorter
  tests. The escape the
  node-only seconds were meant to give does not reach such a test.
- **No node was held for it.** A node is held for a long entry (240 s or
  more), a node-only entry and a heavy one (`World::hold_for_long`).
  `iam.corpus` is none of these past the seconds: it books 3.8 cores,
  below half of what a node's CPU gate lets an entry of `NODE_WALL` or
  more book (4.5 of 9, `HEAVY_SHARE`). A node takes it only while the
  entries there book at most 5.2 of those 9 cores. The check's ctest and UI
  steps kept every node above that until they ran out of entries to place.
  Within the seconds it was a node-only entry, but ranked below the
  `f3d.corpus_designs` parts for the nodes held (at most half of the nodes,
  the older check's entries first), so it had not got one by then.

Now a test of a `--node-only` run predicted at least `NODE_WALL` stays a
node-only entry with `here_if_no_node` over the whole run
(`runner::node_only_long`), as a test labelled node-only does
(mitcad#5268). The queue holds a node for it past the seconds too, the one
whose entries end first (`World::drain_node`). A test no node could take
still starts on the machine of the runs at once (`World::strand`). The
run's tests predicted below `NODE_WALL` may still go to the machine of the
runs past the seconds, so that the run never waits for a node without end;
a rerun, a test lost twice and a fixture's test keep their own rules. The
run's placement line says so (`those predicted 75 s or more over the whole
run`). The rule travels with the check's own runner, not the queue's
program: the queue keeps node-only entries since mitcad#4759.

Left as they are:
- **The cap on the nodes held** (`cluster::long_holds`, half of the nodes,
  over every check, the older check first). With two checks at once and
  few nodes up, the newer check's corpus parts wait for a hold. In
  bundle-dev-1136 an older check ran beside the whole corpus step. Six
  nodes took corpus tests there, and the parts started in four chains, each
  part on its node at the moment the part before it ended there. In
  bundle-dev-1153, beside an older check, `f3d.corpus_designs.1` started at
  343 s and ended the step at 709 s, its other parts ending by 865 s.
  With 4 nodes up (bundle-dev-1160) the parts alone ended at 821 s. Such a
  step stays over 720 s by the capacity left to it, not by a rule that
  leaves a test unheld.
- **`f3d.corpus_designs.1` runs 314 to 409 s on a node** (19 checks from
  bundle-dev-1137 on), over 5 minutes by its longest design; it is filed
  with the other tests over 5 minutes as mitcad#5868.

Tested in `runner.rs` (which tests of a `--node-only` run stay node-only
past its seconds) and `queue.rs` (the reported case: as a plain entry no
node is held for it and the short tests fill every node; as a node-only
entry the node whose tests end first is held for it, takes no short test,
and it starts there once they have ended).

## Compiles on a node that runs no entry (mitcad#5631, second round)

With mitcad#5631's first change on the queue (the pins 74f37797db3b and
c0b7c0b1ce8c, queue rules 7054f5d31290), the corpus step still took over
720 s in 6 of the 11 bundle checks of 20 and 21.12.2026 (bundle-dev-1146
731 s, -1153 867 s, -1156 747 and 811 s, -1157 1196 s, -1160 971 s). Its
late tests were others each time (`iam.corpus` from 1008 s in -1157,
`freecad.corpus_designs` to 969 s in -1160, `f3d.corpus_designs.5` on part
7's node in -1153). Read from the check history, the cluster's activity log
(each node's entries and load every minute) and the compile gate's log of
the units it ran on nodes:
- **Whole nodes ran no entry while hundreds waited.** In bundle-dev-1157
  node-106 and node-159 held no entry of the queue for 22 and 29 of the
  check's 29 minutes with 50 or more entries waiting (1500 to 2700),
  their memory nearly all available and their load near 0; in -1160 six
  nodes for 13 to 33 minutes, in -1163 three for 13 to 26, in -1153
  node-225 for 15. Neither the cluster's watch nor a run had left them out.
- **The compile gate's units ran there.** Nearly every such minute came
  within 10 minutes of a remote rustc unit on that node (22 of 22 and 24
  of 29 in -1157, all of them in -1153, -1160 and -1163); the gate sends
  its units, and the machine of the runs its distcc jobs, to the nodes
  with the most memory free, the ones running no entry. Each unit runs in
  a scope with a
  memory limit (its booking and 1 GiB, 2 to 4 GiB), distcc reserves its
  eight jobs' 5 GiB for two minutes after a compile, and the node's agent
  reports that room as `mem.reserved_unused`, which a reading takes off
  the available memory (`cluster::parse_reading`).
- **So the node's idle reading was about nothing.** mitcad#5656's idle
  reading (`queue::IdleMemory`) keeps the smallest available memory a node
  showed while it ran no entry, for 10 minutes. Taken during such a burst
  it left the node a budget near 0 by `cluster::idle_cap`, below what every
  test predicts (`cluster::may_leave`): the node took nothing, stayed the
  one with the most memory free, and the next units went there again. In
  -1157 node-106 took entries again about ten minutes after its last unit.
  The late corpus tests waited for the other nodes, which the check's
  ctest and UI steps kept full.

Now a reading with room reserved (`Reading::reserved`, the agent's
`mem.reserved_unused`, 0 while nothing compiles there) is no idle reading:
it neither starts nor replaces the one kept. What the node keeps for
itself while idle still counts as mitcad#5656 meant. Tested in
`cluster.rs` (the reading keeps what was taken off) and `queue.rs` (a
reading with room reserved is no idle reading; the reported case: a node
that read 2 GiB available during a burst of units takes a heavy corpus
part and a short test a minute later, not the machine of the runs).

Not explained by this: bundle-dev-1146 (731 s) had no such node; its last
two tests (`freecad.reported`, `freecad.corpus_designs`, 43 and 46 s)
started 110 and 136 s after the step's other tests had ended.

## One ledger for a node's memory (mitcad_private#396)

A node ran out of memory when a check's build step, which the nodes'
agents had placed there without a claim in the cluster's test queue, ran a
large crate's rustc under the node's compile gate, while the queue had
placed tests on the same node: the gate counted only its own tokens and
the queue only the node's available memory. Now the step and the gate
book through the same ledger:

- The check script asks the queue right after the test runner is built,
  before the crates' test build and the build step start, and every heavy
  step on a node then books its node through the queue (`--queue`, with a
  `--node-wait` of `MITCAD_STEP_NODE_WAIT`, 60 s, unless the step gives its
  own; `step_order_node_queue` in `tools/check-step-order.sh`). The queue
  holds the step's claim out of the node's budget while it runs. The ctest
  step beside the build reuses the queue's answer. The crates' test build
  gives its own wait (`MITCAD_CARGO_NODE_WAIT`, 7200 s) when the check's
  caller frees its lock on the phase file: one request that the check stops
  when the build step ends, so that a node stays held for it all that time;
  the queue forgets a request whose process is gone
  ([docs/development.md](../../docs/development.md#the-crates-tests-and-the-check-lock)).
- `--step-on-node` gives its command `MITCAD_GATE_REFUSED_MARKER`, a file
  beside the step's log (`<log>.gate-refused`, emptied first). The node's
  compile gate also checks the node's available memory, less the room the
  agent reserves for its compile scopes and distcc, less its own tokens'
  unused room; inside a node step it waits at most 300 s and then refuses
  the compile, writing a line into the marker. When the step's command
  fails and the marker has a line, the step exits 75 (`gate_refusal`): the
  check runs it again on its own machine, and the step's line says so.
- distcc's host list on the node leaves out the other nodes whose step
  lock is held when the step starts, read from `/proc/locks`
  (`flock_keys`, `busy_nodes`), never by taking a lock, which would turn
  another step away for that moment.
- A step started with `--queue` that runs on a node the queue did not give
  it (the queue did not answer, is older than mitcad#4759, or failed while
  the step waited) appends a line to `state/steps-unbooked.log` beside the
  cluster watch's `kept-out` (`unbooked_file`, `unbooked_line`); the watch
  raises an alarm for each new line.

## No core dump in the build root (0.95.0 release fix)

The Linux release runs its tests inside the Ubuntu 24.04 build root
(`tools/dev-env/build-root.sh`, and on the nodes through the same script).
bwrap gives the root a mount namespace of its own but no PID namespace of
its own. A host whose `core_pattern` pipes to apport therefore keeps no
dump of a test that crashes there: apport runs in the system's first
namespaces and, by its own rule (`_check_global_pid_and_forward` in
`/usr/share/apport/apport`), ignores a crash from the first PID namespace
and another mount namespace ("crashed in a separate mount namespace,
ignoring" in its log). A crash in a PID namespace of its own goes to that
namespace's apport through its `/run/apport.socket`, and with none is not
kept either. (The root's `/var` is its own, so it would not see the host's
`/var/lib/apport/coredump` anyway.) A plain pattern, as on the nodes, is
written in the crashed process's own mount namespace and works there.

- `crash::kept_nowhere` tells that case from this process's `/proc`: its
  PID namespace link against the first one's, else the root mount's ID in
  its own and in process 1's `mountinfo` (the same mount in the same
  namespace, a copy with another ID in another). When process 1's mounts
  cannot be read, nothing is told.
- Both checks run the crash first and ask only when it left no
  backtrace: `a_crashed_test_program_leaves_its_backtrace` then prints
  `skipped:` with the reason (as for another handler or a hard limit of
  0), and the self-test's probe (the same rule in bash) gives a `skip:`
  line for the run and ends with ctest's skip, 77 (`SKIP_RETURN_CODE`),
  when nothing failed. A run in apport's namespaces (the check's runs on the
  host and on the nodes) is never told so: a crash that leaves no backtrace there still
  fails both.

## The memory of a crash's backtrace

gdb indexes all debug information of a program, and of every library the
program had loaded, before it prints the first frame. For the debug application (755 MiB of `.debug_info`) that
takes 7.7 GiB and a minute and a half. When a change breaks the
application's end, every UI test crashes within minutes, and several such
gdbs at once run a cluster node out of memory. `src/backtrace.rs`
therefore reads a dump in two stages.

| How gdb reads the application's dump | Peak memory | Time | Frames |
|---|---|---|---|
| in full | 7747 MiB | 95 s | all, with lines and arguments |
| from a copy without debug information | 1521 MiB | 8 s | all, by name |
| `-readnever` | 1355 MiB | 5 s | lost at the C library's `abort` |
| in full, with a `.gdb_index` | 3067 MiB | 42 s | all, with lines and arguments |

(One dump, 22.12.2026. Making the index takes 8091 MiB and 189 s.)

A small program can load a large library (mitcad#6809). In a Linux debug
build the geometry tests load `libmitcad-core.so`: 164 MiB of
`.debug_info` and 291 MiB of symbols, beside 0.3 to 29 MiB of the
program's own. gdb, which had 512 MiB for a program that small, was killed
while it read the libraries' symbols, after its list of the threads and
before the first frame. The dump of the browser component's helper program
(24.12.2026), whose browser library has 2 MiB of `.debug_info`, 1 GiB of
other debug sections and 188 MiB of symbols:

| How gdb reads the helper's dump | Peak memory | Time | Frames |
|---|---|---|---|
| as it is | 1350 MiB | 35 s | none: gdb 17 itself crashed reading the library's debug sections |
| the library from a copy without debug information | 1211 MiB | 4 s | all, the library's by name |

So the memory a gdb needs is reckoned from the program and all its
libraries together (`need`): 256 MiB, 9 MiB for each MiB of `.debug_info`
and 6 MiB for each MiB of the symbol tables (`.symtab`, `.strtab`), which
covers every measurement above.

- **The first stage, for every crash** (`<log>.crash-<n>.txt`), at most
  two at once on a host (locks in `/tmp`, waited for up to 60 s, unlocked
  at the stage's end and not only closed, as a program being started has
  copies of the open files):
  - A program that needs at most 512 MiB with its libraries is read as it
    is, within 512 MiB. That is the full backtrace already.
  - Of a larger one, gdb reads the program and each library that has more
    than 64 MiB of `.debug_*` sections from a copy without them
    ([below](#the-copy-without-debug-information-mitcad7765)), which keeps
    the symbols and the unwind tables: every frame by name, without lines
    and arguments in those. The
    file names them. The first crash with such a file in a check makes its
    copy, so a check without a crash makes none. Without a copy, gdb runs
    with `-readnever`, and the file says that the stack may end early.
    When none of them is that large, gdb reads them as they are, within
    what they need.
  - gdb takes a program's copy by its name on the command line, but a
    library only where the dump says it was. So a crash gets a folder tree
    of its own in the check's folder (`objects::Tree`), which gdb takes for
    the root of the file system (`set sysroot`): links to the files the
    dump names, a copied library's link leading to its copy, and the links
    in their folders by which the loader found them (`libx.so.8`). The tree
    goes when the dump is read, and the backtrace names the libraries by
    their own paths.
- **The second stage, for the first crash of each kind in a check**: the
  full backtrace, `<log>.crash-full-<kind>.txt`. Every other crash's file
  names that file, or says why there is none.
  - The kind is the program and the crashing thread's first frames after
    the crash handler's own, up to and including MitCad's first one, at
    most five: as the check script tells crashes apart for its reruns
    under gdb. The handler's frames are those of
    `tools/ui-failure-line.py` (`HANDLER_FRAME`); a test compares the two
    lists. A crash whose stack names no frame has no kind and no second
    stage.
  - A crash claims its kind with a file in the check's folder
    (`<kind>.try-<n>`, made exclusively). The next try is free only after
    one failed or its host was lost, and three are all.
  - Never inside a UI test's own time limit (`--crash-backtraces`), at
    most once in the runner itself, which starts no test meanwhile, and
    not on a node when the test's time limit is too near for gdb to end
    20 s before the runner gives the test up.
- **The variables:**
  - `MITCAD_CRASH_GDB_DIR`: the check run's folder of claims and copies.
    The check script makes it and removes it at its end; the runner never
    makes it, so a late test of an ended check claims nothing.
  - `MITCAD_CRASH_GDB_GATE`: a command that books memory on the host.
    `<command> --crash-gdb --mib N --what KEY --timeout S [--slice S] --
    PROGRAM ARGS...` runs the program within that much memory, or exits
    with 75 at once, a line of why printed and nothing run. 124: stopped
    after S seconds; 137: killed at its limit. On a node the first stage
    of a large program is booked too (asked again for up to 60 s), and the
    second one for up to 30 s; elsewhere the first stage runs in a scope
    of its own with a memory limit, in the runner's slice.
  - With neither (a run of the runner by hand), gdb reads every dump in
    full, as it is. A node never does: without the command it reads names
    only, and without `systemd-run --user` nothing but what is booked.

### The copy without debug information (mitcad#7765)

`objects::copy_without_debug` copies the file's ranges to the same places,
leaves holes where whole megabytes hold nothing but debug sections, and
clears those sections' headers, so gdb sees a file without them. The system
copies the ranges (`io::copy` between two files, `copy_file_range` on
Linux): on a file system that shares blocks the copy reads and writes next
to nothing, and on a node the file server makes it, not the network. It
takes no memory worth booking and holds no slot.

`objcopy --strip-debug` made the copy before. For `libmitcad-core.so` (1.5
GB, 730 MB without its debug sections) it read and wrote all that was left,
which waited on a busy disk: of the 60 runs of
`repo.crash-backtraces-library` before the change, with a median of 21 s, 12
took 28 to 57 s with the same 17 s of CPU time, and in 9 of those
`repo.crash-backtraces` beside it, which makes no copy, kept its usual time.

### The tests of a crash's backtrace

Tested in `src/backtrace_tests.rs`, with stand-ins for gdb and the
booking command: the kinds of crashes (from the dump of the table above),
the claims, the slots, and each way a gdb ends (refused, killed at its
limit, no scopes, too near the time limit, no copy, a large library of a
small program). The weights, the copy and the tree are tested in
`src/objects.rs`.
The ctest `repo.crash-backtraces-library` proves the small program the
whole way (`tools/check-crash-backtraces.sh --library-program`): the
geometry program `test_crash_in_library` crashes in a function that
`libmitcad-core.so` calls, and its file must name that function, the
library's one that called it and the waiting thread's. It is there only in
a build with the shared core, and is skipped where the self-test above is.

## Tests labelled here-only (mitcad#5694)

A ctest labelled `here-only` (one `LABELS here-only` in its
`set_tests_properties`; `ctest::HERE_ONLY_LABEL`, `TestDef::here_only`)
runs only on the machine of the run: it uses what the nodes' root lacks,
so a node would only skip it. `core.fea_gpu` is the first: the nodes have
no Vulkan driver, so placed there it is reported as skipped although the
machine of the runs may have an adapter. The test is placed as a fixture's
setup or cleanup is (`TestDef::keeps_here`, `cluster::Movable::fixture`):
no node takes it, by the run's own rules or through the queue, whose
entries already carry that field, so the queue needs no change for it. A
run without nodes runs it as any other test. It belongs only to a test
that cannot do its work on a node, since the machine of the runs has the
most to do. An earlier runner does not know the label and may still place
the test on a node, where it is skipped as before. Tested in `ctest.rs`
(the label) and by the placement rules' tests of a fixture (`cluster.rs`,
`queue.rs`).

## What a first run keeps busy (mitcad#7520)

A test without a history books its siblings' median cores or the default
([the profile file](#the-profile-file)), and on a node a guess too low let
other entries start beside it whenever the node's measured load was low
for a moment. In bundle-dev-1336's check
`cli.combine_wrapped_tube_ring_reported.bent-Body92` ran for the first
time: it booked 4.2 cores and kept 10 busy for 979 s, the node's threads
all busy with a load of 28 to 32, and `ui-render-image`, started there
meanwhile, took 69 s instead of 53 s with the same CPU time.

The queue's service now goes by the node's readings for such an entry
(`queue.rs`, `Service::note_shown`): from 10 s after its start each new
reading counts the busy threads beyond what the node's entries book, in
equal parts to its entries without a history, and a running entry books the
mean of its readings where that is more than its guess. So a test of serial
and parallel stretches books what it keeps busy over its run. Its own first
run then gives its history, and it books that. Not counted: a reading while
compiles reserve room on the node (`Reading::reserved`), UI entries (they
book their measured runs, `queue::ui_cores`), a check's steps, and the
machine of the runs, where other jobs run too. Tested in `queue.rs` (the
reported case: the UI entry waits until the test has ended; beside a test
with a history it starts as before).

The other slow run of the ticket (bundle-dev-1334's check, 72 s) was no
matter of placement: all of node-127's UI tests stood still together for
about 23 s, and tests on three other nodes for 12 to 19 s within the same
two minutes, while the machine that serves the nodes' files had all its
work waiting for its disks 27 % of the time (`io_full` in the cluster's
activity log). A UI test's step that takes some 20 s longer on every test
of a node at once is such a pause, not the test. What loads the disks in
such a pause is recorded since mitcad#7575 (below).

## A time limit under load (W-133)

With more tests on a node than processors a sound test takes up to twice its
time. Three things keep that from its result (W-144):

- **The wait for a processor does not count** (`src/limit.rs`). A test is
  stopped when its time by the clock less that wait reaches its TIMEOUT, and
  always at three times its TIMEOUT. A test that hangs asleep waits for no
  processor and is stopped at its TIMEOUT, as before. The wait is the `some`
  total of the `cpu.pressure` of the test's scope, or without a scope (or
  without pressure information in the kernel) the run-queue waits of its
  threads (`/proc/<pid>/task/<tid>/schedstat`, every 0.5 s the longest of
  any one thread). A test of more threads than the host has processors waits
  for its own too. The side that starts the test's ctest keeps the limit: the
  runner here, `--node-exec` on a node, which answers with the wait; the
  ctest's own limit is raised above it in
  [its test folder](#ctests-own-files). On Windows and macOS the wait is not
  known and ctest keeps the limit by the clock.
- **The check script's UI tests on nodes** (W-540) have the same limit: with
  `--on-node ... --time-limit SECS` the node's side keeps it, less the wait and
  at most three times by the clock, and ends the command as `timeout -k 30`
  does (SIGTERM, so that the test cleans up, 30 s later SIGKILL); the exit
  status is then 124. The wait comes back in `<log>.usage` and goes through
  `ui-runs.tsv` into the history. A UI test on the machine of the run keeps
  `timeout`'s limit by the clock, and its wait is not measured.
- **A test that ran out of its time runs once more alone** and that result is
  the test's (`Runner::run_again_after_timeout`): a pass there is a pass, a
  failure or a second timeout stands. It is placed as a rerun after a memory
  limit, on an idle node that takes nothing else meanwhile, or here while
  this machine is below `--sensitive-load` and runs no other test. The first
  4 such tests of a run go first (`TIMEOUT_RERUNS`); the others wait and
  follow, 4 at a time, once one of those has ended in its time, passed or
  failed. When none has, a broken build hangs and their timeouts stand. A
  test that had its host to itself already runs again only when other work
  loaded that host to `--sensitive-load` (0.7) or more. Once nothing else of
  the run is left, a rerun waits at most 300 s for an idle host
  (`TIMEOUT_RERUN_WAIT`) and then runs here. Only in `--schedule`. UI entries
  that ran into the limit beside others keep their own rerun alone
  ([UI entries at once](#ui-entries-at-once)).
- **The history** keeps the wait beside the wall time (`waited`), and the
  prediction takes it out (`profile::own_runs`), but not below what the test
  takes in its runs that hardly waited (up to 5 %), or in its shortest run
  when all waited: in a test of many threads the others go on while one waits.

`status.txt` gets a `time` line when a test runs out of its time and, after a
pass, an `again` line; the end report says `Run again after its time limit:
<test> passed (on <node>): stopped once at its time limit on a full host (load
0.93), then run again alone, and that result counts`. The rerun's output is in
`logs/<test>.calm.log`. Both attempts go into the test's profile; a time limit
sets no timing-sensitive mark. The tests that check their own speed (RUN_SERIAL
with the label `timing`, UI entries marked `# check-all alone:`) run alone on
their host from the start.

Tested in `limit.rs`, `sys/mod.rs`, `profile.rs` and `runner.rs`, and with
made-up waits (a folder of files in place of `cpu.pressure`,
`MITCAD_TESTRUN_WAIT_FILES`; a test without a file there has its real wait) in
`tests/runs/time_limit.rs` here and in `tests/runs/cluster_nodes.rs` on fake
nodes; the check script's part in `tools/test_ui_step.py`. That the real files
are read (W-757) is tested with two busy loops on one processor: both files in
`sys/unix.rs`, `schedstat` up to the history in `time_limit.rs` and up to
`<log>.usage` in `cluster_nodes.rs`, there through a fake ssh. The same on a
real node, from a folder that it shares:

```
mitcad-testrun --on-node <address> --log wait.log -- sh -c 'cpu=$(cut -d" " -f39 /proc/self/stat); for i in 1 2; do taskset -c $cpu timeout 10 sh -c "while :; do :; done" & done; wait'
cat wait.log.usage
```

The third number, the wait in seconds, must be well above 0: about 5 on an
idle node, more on a full one. 0.000 means that the node's files were not read.

## The timing-sensitive mark (mitcad#7480)

A test's profile marks it timing-sensitive (`sensitive`) when its failure
was the load's. The queue then places it on a calm host that runs nothing
else, and at most two nodes hold such a test at once, so a mark must be
earned and must be able to go. The rules are in `src/profile.rs`
(`update_mark`, `passes_to_clear`, `old_mark_goes`); a corpus test is never
marked (mitcad#5631).

- **What sets it.** A test that failed at a mean host load of
  `--sensitive-load` (0.7) or more runs again once in the same run, so on the
  same code, on a host below that load. When it passes there, the load was
  the cause and it is marked. When it fails again, on whichever host, the
  fault is not the load's: no mark. A failure whose rerun did not come marks
  nothing either, nor one whose rerun had a mean load of 0.7 or more itself:
  a test sensitive to load fails there too (a test that loads a whole host by
  itself so never gets a mark). A UI entry that failed beside others is
  judged by the rerun it has anyway
  ([UI entries at once](#ui-entries-at-once)). A test that ran
  into its time limit or its memory limit gets no mark, as before; after a
  time limit it does run again, for its result
  ([above](#a-time-limit-under-load-w-133)).
- **The rerun** (`Runner::run_again_calm`) decides nothing in the run: the
  failure is reported at once, and it stays the test's result. What the rerun
  told is added to its note, the log and `status.txt` (`again`); its own
  output is in `logs/<test>.calm.log`. It is placed as any timing-sensitive
  test, behind the run's other tests, but never starts on the machine of the
  run while that is at 0.7 or more, not even with none of the run's tests
  there (`Runner::not_calm_here`; through the queue it asks for a node only
  then). A run runs at most 8 tests again so
  (`CALM_RERUNS`), and once nothing else of the run is left they get 120 s
  (`CALM_RERUN_WAIT`) before they are given up. Only in `--schedule`, only
  with the profiles written, only for a test with a pass in its kept runs, and
  not for one that another test waits for or that is timing-sensitive anyway
  (`--sensitive`, the label `timing`).
- **The load it goes by** is the one the placement counts: on a node the busy
  threads against what its processor runs at full speed (`runner::node_loads`,
  `cluster::Reading::cpu_share`). A node that runs 11.5 of its 20 threads so is
  full with 0.58 of them busy. The `load` a run keeps in the profile stays the
  share of the threads, by which the prediction picks the calm runs. Both are
  the mean over the test's run, sampled every 0.5 s; a test that ends before
  its first sample has its own host's load at its end (`runner::mean_loads`).
  Until mitcad#7664 that was the load of the machine of the run also for a
  test on a node, so a rerun of a few milliseconds on a calm node told nothing
  while that machine was loaded.
- **What clears it.** Passes at any load: where the queue places a marked
  test the load is low, so passes under load hardly ever came, and the marks
  stayed for good (92 of 6915 tests on 27.12.2026). 10 passes clear the mark
  after the test's first failure by load, 20 after its second, 40 after its
  third and 80 from the fourth on (`load_failures` counts them over the test's
  whole history). A failure by load while the test is marked starts the count
  again. So a test that really fails under load keeps its mark for longer
  each time, though a pass on a calm host does not tell that it bears load.
  Other failures neither clear a mark nor start its count again.
- **The marks of an older runner**, set by any failure under load, have no
  `load_failures`. Each save of the file drops those that the test's kept
  runs do not bear out: its five runs all passed, or one failed below the
  threshold (by the `load` kept, all that is known of an old run). That goes
  for every test in the file, also one that no longer runs. In the file of
  27.12.2026 it drops 84 of the 92; the other 8 failed under load or at a
  limit in their kept runs, and go the same way once those runs have left the
  file.

Tested in `profile.rs` (what a failure and its rerun leave, the passes that
clear a mark, an older runner's marks), `runner.rs` (which failures run again,
when their reruns are given up and which tell nothing, the load of a test
that ended before a sample) and
`tests/runs/cluster_nodes.rs` (two tests failing on loaded fake nodes and running again on a calm host).

## A late answer, and timed tests that wait for a node (mitcad#7521)

`cli.dense_dxf_raise_timing_reported`, a timed test labelled node-only,
takes 34 to 36 s on every node. It took 46 s on one and 80 to 96 s on the
machine of the runs, with the same code. Two rules of the placement were
the cause:

- **One late answer ended the queue for the rest of the run.** An answer
  that did not come within 5 s made the run place its own tests until its
  end. In bundle-dev-1336 that was at 12:14 of 37:46, and the check's UI
  step still went through the queue. Neither counted the other's entries,
  and the timed test, which shares a node with nothing, ran beside seven UI
  tests. Now the run asks again after 5 s, then after twice as long each
  time, at most every 60 s (`Runner::queue_answers`), and goes back to the
  queue once it answers. Its placement line says so: `...; it did not answer
  (<why>): by this run's own rules from 12:14 to 12:19`. The check script's
  UI step starts nothing on a missing answer and asks again; it goes on by
  its own order only after a minute without one (`MITCAD_UI_QUEUE_WAIT`,
  seconds).
- **No node was held for a timed test.** It starts only on a node that runs
  nothing, and the UI step keeps UI entries on every node while any wait. So
  it was the last test left, and after 60 s the rule of mitcad#5652 started
  it on the machine of the runs (bundle-dev-1229, -1317 and -1318), which the
  label is there to prevent. Now the queue holds a node for a waiting timed
  test labelled node-only (`World::hold_for_timed`), one at a time over all
  the checks: the calmest one that takes it now, else the one whose entries
  are predicted to end first. The rule of the last tests left passes over a
  labelled test while a node could hold it (`Runner::waits_for_its_node`);
  with none it still starts here after 60 s.

A timed test without the label keeps its placement: no node is held for it.
Why a labelled test ran on the machine of the runs is in the run's output
(`testrun: <name> is labelled node-only but runs on this machine: ...`).

Tested in `queue.rs` (the node whose UI entries end first takes no further
one and then the timed test), `runner.rs` (the last tests left) and the run
test `queue.rs` (a run whose queue misses one answer goes back to it), and
for the UI step in `tools/test_ui_step.py`.

## What loads the file server's disks (mitcad#7575)

The cluster's activity log (`state/activity.log` in the cluster's folder)
has one pressure reading per host and minute, which tells that the file
server's disks held the checks up, not what kept the disks busy. The test
queue's service (`--serve`) runs all the time on that machine, so it also
records this (`src/disk_load.rs`), on a thread of its own: a read that waits
for the disks holds no decision of the queue.

- **When.** It reads `/proc/pressure/io` every 2 s, and nothing else while
  the pressure is low. High is a mean over the last 10 s of at least 20 %
  `some` or 15 % `full`: over two weeks of minute samples the file server
  was above either in 83 % of the 144 minutes in which three nodes or more
  stood still, and in 16 % of all minutes. `full` alone would miss pauses,
  as it needs an idle processor: in bundle-dev-1337's pause builds kept
  every thread busy, with `some` at 34 % and `full` at 0.1 %. While the
  pressure stays high there is a line for every 10 s, and one for the rest
  when it falls. Each compares the counters at its start and its end.
- **The line.** An event like the log's others (`t`, `src` `disk-load`,
  `ev` `high`, and `d`, the largest process and node in words), with:

  | Field | What it holds |
  |---|---|
  | `secs`, `psi` | the seconds it covers, and the highest pressure in them |
  | `disks` | each disk's MB read and written, operations, their mean time (`ms`) and the share of the time it had work (`busy`, %) |
  | `pools`, `datasets` | the ZFS pools' MB from and to the disks; the datasets' MB, also those the cache answered |
  | `nodes` | the MB each node read and wrote over its NFS connections (`ss`), also those the cache answered |
  | `processes` | the six largest groups of one name in one folder: how many, their MB, the command line of the largest |
  | `seen`, `unread` | the MB of all processes whose bytes could be read, and how many could not |
  | `waiting` | the processes waiting for the disks at the end, by name; `nfsd` is the nodes' work |

- **Without root.** The kernel tells a process's bytes to its own user only;
  the other users' processes are just counted, and the kernel's NFS threads
  show in `nodes`.
- **Bytes of different kinds do not add up.** ZFS counts a process's bytes
  before compression and only what its cache did not hold; a pool's and a
  disk's are as stored; a node's and a dataset's come from the cache too.
  Each ranks the loads of its own kind.
- **Short-lived processes.** One that ends hands its bytes to the parent that
  waits for it, so a build's compilers show there. What such a child had
  moved before the line's time is taken off again.

A disk with few MB and a high `ms` was slow by itself; one with many MB was
loaded by what the line names. Tested in `disk_load.rs` with a made-up
`/proc`: a record at high pressure, none at low, and a child that ended.

**The first pause read so** (28.12.2026, 03:10:35 to 03:11:36, by a script
with the same readings before the service had them): five UI tests on five
nodes, started within 13 s, ran 13 to 26 s over their medians, four of them
held 17 to 26 s before their application's start; in the rest of that check
13 of 1619 were as late. The server's pressure reached 43 % `some` and 31 %
`full`. In each of the six records the largest reader was one `find` for a
file name over the whole folder of all work trees, 7.2 of the 15.6 GB the
processes read, and the largest writer another check's build (in part the
geometry library's archive), up to 2.1 GB in 10 s. The disks were busy 32 to 63 % of the
time at 0.3 to 0.5 ms an operation: many small reads, not a slow disk. The
node of the longest wait showed only 2 % I/O pressure of its own meanwhile,
so a pause is looked for in the server's records, not in a node's.

**So a search names its folder** (mitcad#7636). A `find`, `grep -r` or `rg`
for a file or a word starts in the one work tree it is about, never in the
folder that holds all of them or all slots of the geometry library's lab.
Whoever reads the log's last events leaves the `disk-load` lines out: a
pause of seven minutes has more than 40 of them.
