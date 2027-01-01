# The .f3d import: time, memory and parallel work

The time limit, the stop and hangs, the memory guard, definitions evaluated
in parallel and the work beside the replay. Part of the [.f3d
import](f3d.md) notes; the [import documents](../README.md#documents) list
the other topics.

Tests named below that no longer run (taken out on 27.12.2026, their reasons
in that change's commit): `cli.f3d_compare_booleans_probe`,
`cli.f3d_reported_context_texts`, `cli.f3d_reported_context_texts_more`,
`cli.f3d_reported_spring_generator`,
`cli.f3d_reported_spring_generator_sizes`, `cli.f3d_stored_profile_face`,
`cli.f3d_trace_cut_probe`, `cli.f3d_tube_valley_end_rounding`,
`cli.import_f3d_last_item_refused`,
`cli.import_f3d_package_time_limit_retry`.

## Time limit, stop and hangs

**Time limit.** `time_limit` (`--time-limit`) seconds after the start, the
remaining items are no longer walked one by one (mitcad#5976): the
modeling items left take the file's last history state together, as one
base feature at the end, the other items left (sketches, planes, joints)
come in skipped, each with the note "the import's time limit was reached",
and the final bodies are compared by volume only. The application sets none:
its imports run to the end unless the user stops them. The limit is one
deadline for the whole import (mitcad#5892, `mitcad_import::ImportDeadline`):
it counts from the start of the import of the design opened, reading its
file included, on the import's clock, and the documents it refers to and
every try the watchdog runs again (below) have what is left of it, not
the whole limit again. Once it is over a replay tries no definitions,
so the time after it goes to bringing the file's last state in and, in
`mitcad-cli import-f3d --save`, saving; those are not bounded by it, and
`hang_limit` keeps its own meaning (no progress for that long). A try
run again after the deadline says so in the report's warnings ("the
import's time limit of … s was over when it ran again"). Before, each
document's import and each try started the limit again: a large package
with `--time-limit 900` ran for more than two hours and ended without a
result. The limit, a stop and the hang limit also end the reading of the
file (mitcad#6090, *The reading of a large package*). The documents take at
most half of the time left when their imports start, and the item being tried
ends with the limit; what comes after the limit, and how long, is in
*After the last item of a large package* (mitcad#6827).

**Item time.** An item's definitions are tried for `item_seconds` (60 s, or
the seconds of `mitcad-cli import-f3d --item-time`, mitcad#7056;
the part of it on bodies brought to the state before it exactly gets half
again). The first route, an item's state from its own start, has half
of it; `own_start_time_scale` (`mitcad-cli import-f3d
--own-start-time-scale`, `Options::own_start_scale`) multiplies that half
alone, for a debug build's checks (mitcad#847). The definitions are evaluated with a monitor whose deadline is the
end of that time (`RecomputeMonitor::within`, mitcad#69), so that the
kernel's long operations stop inside one definition (a rectangular pattern
of 35 × 35 copies took 113 s): the definition fails ("the item's time was
over before its definition was evaluated") and the item gives up like one
out of time.

**What the times measure** (mitcad#874). Every time limit of the replay
(an item's time and its shares, a definition's own time, the import's
`time_limit`, the comparison of the final bodies) is on the import's
clock (`mitcad_model::monitor::now`), not the wall clock. On Linux it
moves as the wall clock does while the process's threads get the
processors they want, and more slowly while they wait for processors
that other work holds: every 0.1 s it takes, over all the process's
threads (`/proc/self/task/*/schedstat`), the time they ran and the time
they waited runnable, and moves on by that interval times the share they
ran. A thread that waits for something else (a lock, a worker, the
user) counts as on the wall clock. A thread whose core's other logical
processor is busy too runs slower without waiting: once more logical
processors are busy than the machine has cores (`/proc/stat`), the clock
moves more slowly by the share of them that share a core, down to half
(`SHARED_CORE_SPEED`) when all are busy (a pattern that took 34 s alone
took 66 s of the time it ran beside 32 busy processes on 16 cores of two
logical processors). Between two measurements the clock moves at the share
last measured, so when the load grows it has run ahead of what is then
measured; it goes on at half its share (`PACE_CATCH_UP`) until the measured
time has come up to it, and never stands still: a time limit that starts
there passes too (it did not while the clock stood, for 0.1 s and longer, and
an item given a microsecond was tried). So on an idle machine the times are the wall
clock's, as before, and beside other work an import decides as it would
alone: before, the wall clock let the load decide between routes (a
thread's offset of the faces it sizes past its 2 s, a definition of 14 s
past its 20 s share, both under load). Beside 0, 12 and 32 busy
processes the five designs of `f3d.corpus_designs` at once gave the same
items, and that pattern took 35.7, 36.0 and 35.1 s of the clock (35.7,
53.9 and 95.7 s of the wall clock). The clock is the wall clock on
other platforms, and the kernel's own comparison of two bodies keeps its
seconds on the wall clock. The trace gives a
definition's time on it, with the wall clock's where the load made that
longer ("evaluated in 0.80 s (2.20 s of the wall clock)").

**Second round without starting again** (mitcad#874). With workers
(`threads` above one), a definition given a share in the first round of
the turns (a definition's share, below) is evaluated on a worker of its own,
the first of a list too: the importer waits for it until its share has
passed, takes it as given way then, as on the document, and the worker
goes on with the item's time. The second round takes its result from
there instead of evaluating it again from the start, and is not passed
over for having run as long as the time left. A pattern of threads
that takes 37 s in a debug build spent its share of 20 s and then the
37 s again (58 s of its item's 60); it now needs its 37 s. Without a free
worker the definition is evaluated on the document and starts again, as
before.

**A definition's share** (mitcad#78). One slow definition must not use up
the item's time before those ranked after it are tried (a join onto a plate
of a thousand holes took a minute where the next definitions took a second
or two). Checked against the history (an item with a state of its own, and
each set of bodies of one without), the definitions are tried in two
rounds (`Turns` in `lib.rs`):

1. In rank order, each with a third of the item's time (`SHARE`); the
   last one, when none waits, with the rest. One cut short at its share
   gives way and waits; the same definition limited to participants waits
   behind it untried (the boolean on fewer bodies takes as long).
2. Those that gave way, in rank order, with the rest of the item's time,
   each only while more time is left than it already ran (it cannot finish
   in less).

Definitions that give a state take seconds (up to about 15 s on bodies of
thousands of faces), so one that runs longer is mostly a wrong guess (on a
plate of a thousand holes the wrong ones took one to two minutes each); one
that would give the state within the item's time still does when those
after it are quick. A smaller share would reach more definitions, but each
one cut short and tried again costs its share. When the item gives no
state, its note names the definition cut short after the longest time
("cut short after 20.0 s: definition 3 of 12 (extrude, join, 1 profile)
(and 2 others)"; the trace has the whole definition).

**A read definition is not overtaken** (mitcad#3853). Whether a
definition ends within its share depends on the machine's load, so a
definition whose inputs are all read from the file (`read_definition`:
its provenance is `read`) that gave way could lose to an inferred one
ranked after it that gave the state at once: the same design came in with
a rounding's edges read on one run and inferred on another. Now an
inferred definition that gives the state while a read one ranked before
it waits for the second round is held (the trace: "held while a read
definition before it is still evaluated"): the first round ends there,
the read ones that wait are tried again first (on their workers, where
they went on), and the one held is taken only when none of them gives
the state within the item's time ("taken, as no read definition before
it gave the state"; it is added again, its results usually from the
document's cache, past the item's time if the read ones used it up). Which one is taken then
depends only on whether the read definition ends within the item's time,
not on its share.

**The item's note as in rank order** (mitcad#4880). An item that gives
no state notes the error of the definition evaluated last. In the second
round that is a definition ranked before those whose errors came in the
first, so whether a definition gave way, which hangs on the load beside
the import, decided the note. The reported wave-shaped rounding's second
definition fails in 13.4 s alone; beside a check's load it ran 22.4 s of
the import's clock (28.5 s of the wall clock), gave way at its share of
20 s, and failed after the third had missed the file's state, and the
item said the rounding failed instead of that its result is not in the
file's history. Now (`RankedError` in `lib.rs`) the error a definition
that ended on its own (`ended_on_its_own`: with a result or an error of
its own, not cut short at a time it was given, nor stopped) sets is the
item's only where no definition ranked after it set one before; an error
that is the item's time (cut short in the second round) still is the
item's, as it would be in rank order. A definition that gave way and
ended in the second round (or on its worker) is no longer counted as cut
short (`Turns::ended`), so the note does not say the time went to it. The
item comes in alone and beside a load with the same note as long as its
definitions end within the item's time. (The import's clock above
counts only the time the threads ran, which per-thread processor time
would count too: the same definition's 22.4 s were 13.4 s alone because
it ran slower while it ran, beside busy logical processors of its core,
which neither clock sees in full. So a definition whose time alone is
close to its item's can still run out of it under load.)

**A fallback that looked like load, from a kernel change** (mitcad#3951).
A design of the backup corpus came in with a chamfer falling back to the
stored bodies in most checks after one bundle, and parametric in a few,
so it looked like an outcome of a busy machine. It was not: the replay
up to the chamfer, its candidate definitions, their order and their
shares were the same in a failing and a passing run, and the first
definition ran to its end in both, nothing cut short. Only the geometry
kernel's answer differed. Replayed on the cluster nodes, one binary gives
one outcome every time: the last release 12 of 12 parametric, the
development build 12 of 12 falling back, and that build with OCCT's
TKFillet library of the same port chain less one patch 4 of 4 parametric.
That patch (3916, a tighter C2 approximation of a chamfer's guide below
1 mm) made the chamfer's walk fail at its size; it was taken out of the
chain (its replacement, port patch 4140, keeps that chamfer building,
mitcad#4140). The check slots' kernel is rebuilt with each bundle's port chain,
so the runs of a check alone do not show which build gave which outcome.
Replay one binary several times (the import lab's `batch` with a list
that names the design several times) before calling an outcome load
dependent. `MITCAD_DRESSUP_TRACE` (set by the `f3d.corpus_designs`
check, `tools/cli/f3d-designs.cmake`) prints a `dressup-trace:` line on
standard error, so into the saved trace, when a chamfer at its size
gives way (with the error) and when the build past the narrow faces
builds nothing or is not sound where it reaches exactly to a far edge,
and, for a fillet whose edges fall into groups apart, each step of the
groups (one of a kind alone, all together at their exact size, each
group one by one, all at once with every way) with its outcome, time
and error (mitcad#4396).

**Stop.** `Options::stop` is a `RecomputeMonitor` that another thread
cancels. `mitcad-ffi` passes the document's job (`import_f3d` under
`attach_job`); the application's import worker cancels it on Stop and Keep
What Is Imported (`app/files/F3dImport.cpp`). Once cancelled:

- the item being replayed and those after it are given up as after the
  time limit (note "the import was stopped"): with a history they take
  their states, without one the stored bodies stand in; sketches and
  construction geometry still come in;
- while an item's definitions are tried, the request is the document's
  monitor, so the kernel's long operations stop inside evaluation and the
  definition fails at once; nothing else (fallbacks, undo) runs with it;
- the final bodies are compared by volume only;
- the report says where it stopped (`stopped`: the item's `index` and
  `name`; no `item` when the stop came after the last one) and warns.

The monitor's test delay slows each definition tried
(`tools/ui-import-formats-test.sh`). A try that hung after a stop is rerun with
`Options::stop_at`: items before the one it stopped at
(`Progress::stopped`, or the one it hung on if it had not seen the stop
yet) are replayed, the rest given up.

**Hangs.** A kernel call cannot be interrupted. With `hang_limit`
(`--hang-limit`; `test_f3d_import --corpus` defaults to 600 s) the import
runs on its own thread (`core/ffi-imports/src/f3d_import.rs`) with a 256 MiB stack
(OCCT recurses deeply; on a default 2 MiB stack features failed from
overflows) and shares its progress (`Options::progress`: a step counter and
the current item). The step moves between kernel calls, also in the
import's own long loops, which tick it after each call
(`mitcad_import::tick`, for the import running on the thread): building
and measuring bodies (a call per body; `Sig::of` ticks), finding faces
and edges by their fingerprints or for a joint's frame, comparing
bodies. Building a body from the file heals it with OCCT's ShapeFix,
which reports its progress face by face (`brep::BuildOptions::progress`,
`f3d_build_body`), and that moves the step too, as does the progress of
OCCT's long algorithms in the definitions tried (booleans, fillets,
sweeps: those a request to stop stops,
`geometry::CancelSource::progressed`). So a long item is no hang; a
kernel call that does not return is (mitcad#82: a large design's first
item, a base feature, healed two bodies of 15 000 and 23 000 faces for
110 s and looked hung under a limit of 60 s). A call can still take
longer than the limit and return: healing one face of that body took
74 s. The tries share such builds (`StoredFile::builds`): a try waits
while another builds a body, and when the watchdog gave the builder up
meanwhile, the builder hands its body over as B-rep data and the next
try reads it instead of building it again (which would take as long and
look hung again; waiting shows no progress either, so a build that does
not return still does). `MITCAD_IMPORT_STALL=slow` makes the file's
first body take 1.5 s to build, for the tests.

When the step does not move for that many seconds, the
thread is abandoned and the import reruns on a new document with the item
in `Options::hung_items`: it takes its history state without trying
definitions (note "the geometry kernel did not finish a definition of
it"), and the report warns. With the import's trace on
(`MITCAD_IMPORT_TRACE`), each definition is named before it is evaluated
("evaluating […]"), so the trace of a try given up ends with the
definition the kernel did not finish (mitcad#495). The items before it
replay as before, so those
whose definitions gave no state (`Progress::failed_items`) take their
states at once in the next try, with the same note
(`Options::failed_items`): a pattern of a thousand copies took minutes in
every try. A hang while comparing the final bodies makes
the next try compare volumes only; a hang elsewhere brings in the stored
bodies without the timeline. A hang after the bodies are in (their names,
appearances and light bulbs, the positions inside other documents, the turn
to stand on Z up) starts no other try: the design comes in as it was before
that step (`KeepDesign`, mitcad#6827). The comparison of one body has a time
of its own and is given up alone past it. A hang before the first item once the time
limit is over first runs the timeline again with every modelling item
taking its state (mitcad#5892): an assembly whose bodies are all in the
documents it refers to has nothing in its stored bodies alone ("the
import stopped before it could recover the design"), and keeps its
components, occurrences and documents that way. The try given up is abandoned
(`Progress::abandon`, mitcad#71): when its kernel call returns it stops
before its next item or definition (a definition's long kernel operations
stop inside, as on a stop), compares nothing and its result never reaches
the report or the document, so it does not compete with the next try for
the processors and memory. The next try waits up to the hang limit for
it to end; when it still runs, the next try starts beside it only below
the tight share of memory (70 %), waiting up to the hang limit again for
that, and at the low share (85 %) the import ends with an error that says
the memory is held by the call that did not return, leaving the document
opened as it was (mitcad#5892; before, the next try started beside it
whatever the memory; under an address-space or data limit the share is
the resident memory against the import's own limit and the memory the
system has left without swap, as a stack reserved is no memory held).
Until then the thread keeps its stack and
memory, so under an address-space limit
(`ulimit -v`) the next thread's 256 MiB stack may not fit: it then starts
on the largest of 64, 16 or 8 MiB that does (a smaller stack can overflow
in OCCT's deepest recursions, which fails that feature, and the report
warns), and when none fits the import ends with an error saying so (it
used to fail with "Resource temporarily unavailable", mitcad#58).
A process that ends while such a thread still runs must not run its
static destructors: on Linux the shared libraries' finalizers destroyed
OCCT's statics under a thread healing a body it built, which crashed
(`mitcad-cli` exited with a segmentation fault after the error that the
import hung, mitcad#82). `abandoned_imports()` (`mitcad-ffi`) counts the
threads given up that still run; `mitcad-cli` and the application's
import worker then end with `std::_Exit` once their output is written.
`MITCAD_IMPORT_STALL=compare` simulates a hang for the tests
(`core/tests/test_f3d_import.cpp`, also under a tight `RLIMIT_AS` on
Linux); `start` before the first item of every try with a timeline,
`first` of the first try only; `dressing` once the bodies are in
(mitcad#6827); `MITCAD_IMPORT_STALL=busy` makes every try build the file's
bodies over and over without progress, so that the import ends hung
while the threads given up are in the kernel
(`cli.import_f3d_hang_exit`, `tools/cli/hang-exit-test.cmake`). A
tapered extrusion whose arcs shrink past their apex, on
which OCCT's draft loops, is refused before the draft ("the taper closes
the profile", `geometry/src/sweep.cpp`). The file is read once, before
the first try, on an import thread of its own and under the same limits
(`MITCAD_IMPORT_STALL=reading` makes a reading that never gets done;
mitcad#6090, *The reading of a large package*): the tries share its
decoded design and its bodies converted to
the neutral model (`StoredFile`), and each builds the OCCT shapes it asks
for (`F3dGeometry`), so a try run again neither reads the file again nor
holds a second copy of it beside the abandoned one (mitcad#80).

## Memory

An allocation that fails ends the process: Rust's cannot be caught, and
the import used to lose everything, also the items done (mitcad#80). So
the import guards its memory (`core/ffi-imports/src/f3d_import.rs`,
`MemoryGuard`, over `mitcad_import_base::memory_guard`), on the
watchdog's loop or, without one, on a thread of its own, every 0.02 s as
the guard of model commands does (mitcad#1493, mitcad#1505): it measures
the process against the
tightest limit it runs under (`core/ffi-kernel/src/memory.rs`,
`core/cpp/bridge/memory.cpp`): an address-space (`ulimit -v`) or data
limit, the memory the system has left (available memory and free swap)
or a cgroup's memory limit (`memory.max` of the process's cgroup v2 and
those above it, against what the cgroup uses less its page cache: a
systemd scope's `MemoryMax` or a container's limit, beyond which the
kernel kills the process, mitcad#885; counted as below when others share
it, mitcad#1339) on Linux; a job's memory limit or
the commit the system has left on Windows; the physical memory on macOS;
and the `memory_limit` option (MiB, against the resident memory). The
`.f3d` import's guard also measures the resident memory against the
memory the system has left without its swap (`MemAvailable`, Linux;
`MemoryUse::within_physical_memory`, mitcad#5892): with swap counted as
memory left, an import can grow on into the swap before it gives
anything up, and the desktop stops responding meanwhile (a large
package's import in the application, with 16 GB of swap, until the
system's out-of-memory killer ended it). Near an
address-space or data limit the memory the C library's allocator holds
free (`mallinfo2`) does not count: it is used again before more is
mapped. Against the resident memory it counts, and the guard gives it
back to the system instead (`release_free_memory`, glibc's
`malloc_trim`; `mitcad_import::FreeMemoryRelease`): an allocator arena
of one thread does not lend its free memory to the others, so with the
definitions and the kernel's operations on several threads a design of
116 items stood at 6.9 GB resident with 4.1 GB in use, and a job's limit
of 6 GB killed it. The guard gives it back once the process has grown by
256 MiB (or an eighth, when that is more) since it last did, and before
it tells the import that memory is tight; at most once a second (it
takes the arenas' locks, 30–90 ms on 5 GB of them).

A cgroup's limit is shared by every process under it: a parent slice's
by all its jobs, and a scope's by the processes started in it. Counted
as the cgroup's usage against its limit, the import's result depended on
unrelated work: in a slice of 36 GiB that other jobs held, 39 of 325
designs, each using a few GiB, saw "33.5 GiB of 36.0 GiB", gave up and
let 613 items take the file's bodies; run in a scope of their own they
gave up none (mitcad#1339). So the guard tells its own pressure from
others' (`cgroup_pressure` in `core/cpp/bridge/memory.cpp`), per cgroup
on the process's path:

- While the process's resident memory is at least half of what the
  cgroup uses (less its page cache), the usage counts against the limit
  as before: the memory is mostly its own.
- Below that, others' memory counts only up to as much as the process's
  own: its resident memory against half the limit. An import of a few
  GiB under a full slice is not tight; one that grows past half the
  slice still gives items up. (The measure is continuous at the switch:
  at half the usage both give the usage over the limit.)
- The cgroup with the largest share is the one the guard acts on.

The reason for this rule rather than waiting for the others' memory to
go back: at a cgroup's limit the kernel takes back page cache and then
kills the process with the most memory in it, so the import is at risk
from its own size, not from the slice's total; and the other jobs may
hold their memory for hours, so an import that waited would only spend
its time budget. Many processes of under half each can still fill a
slice to its limit together; the kernel then kills one of them while
each import's guard counts only its own part, and that is the slice's
configuration to fix (as the test runner does with scopes of their own,
mitcad#872).

The report says whose memory was tight (`limit_kind`): "its own
cgroup's memory limit, mostly the process's own memory" or "a parent
cgroup's memory limit, mostly the process's own memory", or for a
shared one, e.g. "9.2 GiB of 18.0 GiB (half of a parent cgroup's memory
limit of 36.0 GiB, shared with other processes using 24.3 GiB)" (its own
scope: "half of its own cgroup's memory limit …"). The reading of the
cgroup files stays Linux-only; the decision and the walk up the tree
(`cgroup_memory`, given the hierarchy's root and the text of
`/proc/self/cgroup`) run on every platform, and the bridge test
(`core.bridge`, `test_core_bridge bridge memory-guard`) checks them on a fake tree:
a small import under a full shared slice, one that grew past its share,
one that holds most of the usage, and a limit on its own scope, shared
or not.

- At 70 % of the limit (and each 5 % more) memory is *tight*
  (`Progress::tight_on_memory`): before its next item the import drops
  the cached results of the definitions it tried and the bodies of the
  history states behind the replay (`Oracle::release_behind`,
  `StoredGeometry::release_before`), which are built again if they are
  asked for; what it imports stays the same.
- At 85 % it is *low* (`Progress::low_memory`), and also from 50 % on
  when the memory grows so fast that it would get there within 0.1 s at
  the rate it kept up over the last two measurements (the slower of the
  two; mitcad#1505, the look-ahead of the guard of model commands,
  `mitcad_model::monitor::memory_guard`: a boolean of many B-spline faces
  grew by about 6 GiB a second and passed a limit measured every 0.1 s
  before the guard saw it near; the report's memory then reads "growing
  too fast to go on, 2.5 GiB of …"). A single jump between two
  measurements is not growth to go on with: a new thread's allocator
  arena, one large buffer or another import of the same process moves a
  data limit's reading by hundreds of MiB at once, and looking ahead at
  such a jump cut an ordinary extrusion short at 40 % of the limit.
  Growth is memory the process holds: an address-space or data limit
  counts a thread's stack whole when it is reserved, so there the guard
  takes the slower of the reading's growth and the resident memory's
  (`MemoryGrowth`, `MemoryUse::held_share`; mitcad#7110: seven definitions
  started ahead at once reserved 0.8 GiB of stacks, 64 MiB for each worker
  and as much for its boolean's thread, with less than 1 GiB held; when
  their start fell across three measurements the item took the file's
  body, else it was parametric). The
  definition being evaluated is cut short as on a stop and its item
  takes its history state (note "the import ran low on memory"), as do
  the modelling
  items after it until the memory is back under 70 %
  (`Progress::memory_recovered`); the import drops what it can as above,
  and from then on caches at most 256 MiB of results
  (`CACHE_AFTER_LOW_MEMORY`). A definition's own memory goes when it is
  cut short, so the import usually goes on with the next item (a
  rectangular pattern of a thousand copies took 8 GB in one definition).
  Where it stays low for 100 items in a row the walk over the timeline
  ends and the items left take the file's last state together (*What still
  grew after the undo steps were merged*, mitcad#6475).
  The final bodies are compared by volume only if the memory is still
  low then. The report says where it first ran low, how much was in use
  and how many items it gave up (`low_memory`, and a warning).
- A kernel operation whose allocation fails (OCCT's
  `Standard_OutOfMemory`, `std::bad_alloc`) fails with "<operation>:
  out of memory" (`geometry/src/util.hpp`, `KernelError::OUT_OF_MEMORY`)
  instead of ending the process; the import takes it as low memory.
  `MITCAD_TEST_OCCT_OUT_OF_MEMORY=<operation>` makes one fail for the
  tests.
- OCCT's allocator throws `Standard_OutOfMemory` instead of returning
  null, and counts its failures, per process and per thread with the
  jobs of OCCT's thread pool it ran (patches 0030 and 0031 of the port,
  mitcad#132):
  OCCT's collections wrote to the null block, and a large design under
  the corpus runner's 4 GB limit crashed in the checker
  (`CSLib_Class2d`) while one of the file's bodies was healed. The
  checker and the healing catch OCCT's failures inside and go on (the
  checker then calls a sub-shape invalid), so a moved count is what
  tells: a kernel operation and the checks whose thread's count moved
  (`geometry::failed_allocations_in_thread`) fail "out of memory", a
  body of the file whose build moved it does not build ("building a
  body of the file: out of memory", the import is low on memory), and
  the memory guard takes a process count that moved since its last
  measure (`geometry::failed_allocations`) as low memory ("an
  allocation in the geometry kernel failed"; when the operation that
  failed reports it later, as it does when the guard polls first, the
  report tells the operation's words), also for failures on threads of
  no import. An operation on another thread at the same time is not
  failed by them.
  `MITCAD_TEST_OCCT_ALLOCATION_FAILS=<operation>` (or `heal`) makes one
  fail and be caught inside for the tests.

The history's bodies are converted keeping only the distinct ones: each
state holds the bodies that differ from the state after it, not a copy of
every body (a design of 256 items took 5.8 GB before the first item that
way, and the memory the allocator kept afterwards left 40 MB of a 12 GB
address-space limit once OCCT's threads started).

The bodies of the history states the replay has gone past are dropped
before each item, not only when memory is tight (`Oracle::release_passed`,
mitcad#885), with what the file's geometry built for them alone; they are
built again if they are asked for. On the design of 116 items above, the
bodies of the 69 states it built (5 000 faces each, healed) and what the
comparisons with them kept on them (their faces' classifiers and grids,
edge geometries) took 1.3 GB and more to the import's end; dropped, none
was asked for again and the import was the same.

A kernel call that neither returns nor reports progress is a hang for
the watchdog, and the try it gives up keeps the call's memory while the
call goes on: every long OCCT algorithm a definition runs takes a
progress range that a stop stops (`geometry::detail::build`). On the
same design a fillet's retry 0.1 % smaller removed the strip it left with
OCCT's defeaturing (mitcad#1106), without a range: a strip 2 µm wide
along 44 rounded edges, 88 faces beside it, which the defeaturing grew by
the strip's 124 mm extent and intersected each with each. Two fillets
hung 300 s each, their abandoned tries grew the import from 2 to 12 GiB,
and 40 items after them took the file's bodies on low memory
(mitcad#1337). Such strips now stay (more than 16 faces beside them), and
the defeaturing stops on a stop.

## Definitions evaluated in parallel

Most of an import's time goes to definitions the history rejects: each
candidate ([*What the history settles*](f3d-history.md#what-the-history-settles)) is a full geometry evaluation. With
`Options::threads` above one (`--threads`, the `threads` option of
`import_f3d`; `mitcad-cli` and the application use the logical cores, at
most 8; `test_f3d_import` one unless `--threads`), the definitions ranked
after the one being evaluated are evaluated ahead by workers (`ahead.rs`,
mitcad#95), and the import is the same as with one thread, only faster:

- **Rank order.** The import still goes through the candidates one by
  one and decides as before; it evaluates candidate *k* on its document
  while workers evaluate *k+1*, *k+2*, … (up to `threads` − 1 at once, as
  far as the item's attempts and a loose match's closer tries reach), from
  the second candidate of a list on: the first is usually the one taken,
  and workers beside it would only take processors and memory from it.
  (A definition given a share goes to a worker of its own itself, the
  first one too, so that it can go on past its share, mitcad#874: the
  import waits for it as it would evaluate it.)
  A fillet's or chamfer's next edge guesses are found and evaluated ahead
  the same way ([*A fillet's next guesses found while the one before them
  runs*](#a-fillets-next-guesses-found-while-the-one-before-them-runs-mitcad6804)).
  When
  it comes to a candidate a worker has evaluated (or waits for it), it
  takes the worker's result instead of evaluating it again. So candidate
  *k* is taken only when every one ranked before it was rejected,
  whichever finished first, and everything that depends on earlier
  outcomes (participants that give what the definition without them gave,
  edges of a fillet that failed, `Turns`) is decided as before. Once the
  import leaves the list (one was taken, or none is left) the workers
  still evaluating are cut short through their monitors, as on a stop; the
  import does not wait for them.
- **Copies of the document.** A worker evaluates on its own copy of the
  document as it is before the item (`Document::fork`: the definition, the
  cached results and the last recompute, shared, with a kernel of its own,
  `Kernel::fork`; no undo history). A feature added there gets the uid it
  would get in the document, and its result the same version. A rejected
  candidate leaves the document as it is (it was undone anyway); its
  results go into the document's cache, as if it had been evaluated there.
  The candidate taken is added to the document again and finds the
  worker's results in the cache (`Document::adopt_results`): the same
  shapes, topological names, uids and notes.
- **Shared shapes.** The workers read the same bodies (the results before
  the item) at once. The geometry's operations never modify their inputs
  (T0e): those whose OCCT algorithms write into their inputs' sub-shapes
  (booleans, fillets, chamfers, shells, healing) work on copies
  (`InputCopy`), a `Shape` keeps what it measured of itself behind a lock,
  and OCCT's handles count references atomically. The cancellation scope
  of the geometry is per thread, and each worker installs the kernel's
  crash handlers and ticks the import's progress (`mitcad-ffi`).
- **Time.** A worker's definition is given the item's time (and its own,
  a sizing offset's); the import gives it the share it would give it on
  the document by waiting for it no longer than that from when it began
  (also a result that came later counts as given way there). One that
  gave way goes on on its worker, and the second round takes its result
  from there (mitcad#874, *Second round without starting again*).
  Results that depend on the time (an item out of time, an import past
  its time limit) can differ, as between two runs with one thread: with
  workers more definitions fit into the time.
- **Memory.** Each worker holds its definition's memory and a stack of
  64 MiB (the import's own thread has 256 MiB). No worker starts while the
  process uses half of its tightest memory limit or more (*Memory*;
  `Progress::set_memory_share`), and at 60 % the definitions being
  evaluated ahead are cut short and evaluated on the import's thread
  instead when the import comes to them; the import's own definition keeps
  the memory, as with one thread. A worker's definition that runs out of
  memory is evaluated again on the import's thread too.
- **Stop and hangs.** While the import waits for a worker it looks for a
  stop, the watchdog's give-up and low memory every 20 ms: a worker that
  does not return does not keep the stop from stopping. The watchdog
  counts the workers' progress as the import's; a worker the import waits
  for that hangs leaves no progress once the others are done, so the item
  is given up as before (`Options::hung_items`). Workers whose result is
  no longer wanted may still be in a kernel call when the import ends:
  `running_workers()` counts them, and `mitcad-ffi`'s
  `abandoned_imports()` includes them, so that the process ends with
  `std::_Exit` as after a hang.
- **A worker that does not stop at the end of its time** (mitcad#434). A
  kernel call that does not check for a request to stop runs on past the
  definition's time. The import waits for such a worker until another
  share of the item's time (the first round's) has passed after the end of
  the time the worker was given (its own time or the item's). Then the
  definition is cut short as if it had stopped there (out of time), and
  the import goes on; at its share the import has gone on already. The worker is left to
  end on its own and counts in `running_workers()`. The case behind it was
  `db73863f` item 88, a fillet whose definition named some edges of a
  closed tangent chain. Its contour's walk inside
  `BRepFilletAPI_MakeFillet::Add`, which no progress range reaches, went
  round the chain for hours, and the import, waiting for the worker, never
  finished. The OCCT port's patch 0840 ends that walk.
- **A pattern along the file's vectors** (W-782). A rectangular pattern
  along entities has a second definition along the stored vectors. Where both
  run the same way (`Candidate::along_vectors`) no worker evaluates it ahead,
  and it waits behind the first one when that has given way at its share
  (`Turns::waits_behind`); it is tried once that one has failed. On a full
  machine the two of item 19 of `0e1db50b` (1,224 holes in a plate, a body of
  4,868 faces) shared the processors for 40 s and the item's 60 s ran out
  (121 s of the wall clock). On nodes less full it took 39.64 s with both and
  39.04 s with one, so the second one costs time only where processors are
  short. Of the 39.04 s the holes' union takes 7.3 s, the cut 21.1 s (its
  section edges 10.0 s of that) and the faces joined after it 10.8 s.
- **The trace's times.** `its thread at work for ... s` behind a definition
  evaluated ahead is the processor time of its own thread (the kernel's
  threads are not counted). A copy's `... s of evaluation` is the import's
  clock's, which leaves out the load beside the import, with the wall
  clock's in brackets where it is notably longer.
- **What stays on the import's thread.** The second round of definitions
  that gave way, the approximate definition taken after a loose match,
  the next history state's fillet and chamfer edge guesses (`Guesses`,
  found between the definitions), the edits of a pattern's extrusions
  (*Profiles a pattern or mirror needs*), and the definitions tried on
  bodies the history holds already (*Bodies the history already holds*).

**Where the time goes.** Workers help only where an item has several
definitions queued and the first ones are rejected; the rest of an import
runs on its own thread as before. On a 199-item design of the private
corpus (time limit 300 s) 46 % of the time went to evaluating definitions
on one thread, 8 % to translating items and the rest to finding fillet
and chamfer edges between the definitions, the edits of a pattern's
extrusions, sketches, the history's bodies and the final comparison;
on a 76-item design 52 % went to definitions and 36 % to finding fillet
edges. Most items take their first definition (sketches, construction
geometry, fillets of edges found by their names, extrusions whose first
profile set is right), and a fillet's or chamfer's edge guesses come one
history state at a time, so its list has one or two definitions when the
workers could start. So an import with eight threads keeps about 1.5 to
2.5 cores busy where a single-threaded one keeps 1 to 2 (the geometry
kernel's own parallel booleans), and designs whose time goes to rejected
extrusions, combines and patterns gain most (up to about twice as fast).
A worker's definition also slows the import's own one where the
processors are all busy: on a machine loaded already, an import with
eight threads can take longer than one with one. *Work beside the
replay* below runs more of an import in parallel.

**The time limit on large designs** (mitcad#181). The five designs of
the private corpora that lost the most items to the 300 s limit (one
thread, as the coverage runs import) spent it, by their traces and
stack samples, on: probing the next states for an extrusion's region
sets while its decoded profiles gave the state (10–30 s an extrusion on
bodies of thousands of faces), the same combine built with each of its
bodies as the target on bodies carrying an approximation (15 s each),
a fillet's edge guesses against later states that gave the same edges
(5 s a state), OCCT's checker on large bodies (37 s for a stored body of
23 000 faces, half of each body built from the file), finding faces by
name on such bodies (each lookup read every face's names) and the
pattern edits of extrusions' other definitions. Each is cut
([*What the history settles*](f3d-history.md#what-the-history-settles), `docs/architecture.md`); the items the
limit took went from 81 to none on a 199-item design (in both corpora),
from 48 to none on a 142-item one (the import 385 → 252 s and
348 → 246 s), from 50 to 45 and from 123 to 86–117 (the load of the
machine decides) on the other two, with no item's outcome changed but
those the limit took. What the two keep (one thread):

- healing the stored bodies of every history state (OCCT's ShapeFix,
  mostly its wires' self-intersection checks: 6–7 s a state for a body
  of 5 000 faces, about 80 such states in one design), which threads
  build ahead of the replay (*Work beside the replay*);
- definitions that do not give the state and use the item's whole time:
  guessed patterns (classifying their copies' points against a body of
  4 500 faces took 10 s a guess), through-all cuts of every body that
  reach stored bodies of 14 000–23 000 faces (OCCT rebuilding the cut
  solid, 30 s a definition), a decoded join that OCCT leaves invalid;
- the first base feature's bodies of 14 662 and 23 430 faces (45 s).

A second round on the six designs that still hit the limit (traces of
each import, stack samples of the slowest items) cut, in the same way:

- **Patterns that are not searched.** A circular or rectangular pattern
  whose decoded definition has read inputs, or whose copied feature did not
  come in, is no longer given the history's suggestions (the other features,
  axes and counts of `guessed_copies`): of the settled patterns with read
  inputs none took a suggestion, while on the rejected ones twenty
  definitions of a large body's copies used the item's whole time (125 s
  and more a pattern, and the rest of the import with it). Two designs went
  from 71 and 37 items lost to the limit to 6 and none (110 → 168 and
  100 → 127 parametric items) with this change alone.
- **Sweeps** take the decoded profiles' regions first (`_f3d_profile_loops`,
  as extrusions do) and no longer probe the next history states for other
  region sets: a sweep along a thread took 12 s the first and 30 s the
  second time to translate, now 0.3 s.
- **Boxes that hold a body.** A pattern decides which of its copies reach a
  body by their boxes, and the name lookups skip bodies by theirs; both
  used the optimal box (`BRepBndLib::AddOptimal`, a particle swarm on each
  spline face: a third of the active time of a pattern over a body of 4 400
  faces). `Kernel::enclosing_box` gives the box of the control points and
  tolerances instead (the tight one where it was measured already).
- **Fillets and chamfers repeated on copies** are applied in groups of 128
  copies: OCCT compares every pair of the roundings of one operation
  (`OverlappingStripes`, a minute for a thousand copies), and the faces at
  the contours' edges are found once per operation, not once per edge.
- **No other extrusion definitions after the time.** A pattern whose
  candidates used the item's time does not go on to edit the extrusions it
  copies (each edit would evaluate the same long definition again).

What keeps these designs from importing within the limit (not import
mistakes, the geometry kernel's time or failure): booleans on stored bodies
of 4 400–14 700 faces (15–70 s a definition, the pattern's or extrusion's
cut), a guide-surface sweep along a stored thread of 720 spline faces that
the kernel fails after 8 s and the variants of which take 10 s each, the
roundings repeated on a thousand copies (the kernel cannot end the rounding
at a vertex on some copies), and the healing of the stored bodies (45 s for
the 14 662-face base feature). An item that fails after such time leaves the
later items on stored states, and each item still takes the item time while
its definitions fail.

A third round, on the two designs that still went past the limit (a
116-item design whose body grows to 5 000 faces over 60 history states, and
the 256-item design of the 14 662- and 23 430-face base feature), by the
import's traces, stack samples and the reference dumps' bodies after each
item:

- **Healed faces reused between history states.** Each state's stored body
  was built and healed with ShapeFix as a whole (25–45 s a state for 5 000
  faces, built again after the limit for every item). A build of a large
  body (256 faces or more) now keeps its healed faces, edges and vertices by
  the content of their data (`brep::Healed`: two 64-bit hashes of a face's
  surface, its loops' edges, their curves and vertices; a part whose key
  the body has twice is left out), as healing left them (what its
  `ShapeBuild_ReShape` put in their place, an edge it split as the chain of
  its pieces, a seam it added to a closed face with the face). The build
  of the body in the next state that changes it takes the faces it shares
  with that build (its base: the same ASM record in the blob's state
  before, `StoredFile::bases`; since mitcad#642 the nearest state before
  that the replay asks for by the timeline) as copies of those healed there, builds the
  others from its data,
  heals only those with ShapeFix (their edges made same-parameter and their
  vertex tolerances fixed where they meet the copies) and checks the whole
  body: when fewer than half of the faces are shared or the result is not a
  valid solid, the body is built and healed as a whole as before. The
  states' signatures stay the same (103 of 104 identical in the 116-item
  design, the other within 5 · 10⁻³ mm³ of 600 000), and a state of 4 500–
  5 200 faces takes 2–7 s instead of 25–45 s (4 300–4 900 faces taken).
  The base is fixed by the file, not by which builds exist (mitcad#243):
  a build waits for its base's build on another thread, and builds the
  base itself when no build of it kept anything yet or any more (a state
  the replay skipped, or released); what a build kept goes when its heir
  is built or no later state has it. Before, the next build took the
  blob's last three builds, which with threads depended on the timing of
  the builds ahead: a body could be healed as a whole in one run and from
  shared faces in another, an edge apart.
- **The body the file continues keeps its id.** A base feature that takes a
  history state paired each new body with the nearest old one; stored bodies
  now carry their ASM record (`StoredBody::lineage`, the same in every state
  of the blob), and a new body with the record of an old one replaces it. A
  split that came in as base features gave its first new piece the id of the
  body it split, so a later cut that names the split's first new body (its
  `body_index` 0) took another piece. The base feature that brings the
  bodies to the state before an item from the item's own start
  (`item_start`: the operations no item names right before its own) is now
  counted as the item's (`Importer::start_bases`): a split whose history
  holds two operations made the new bodies of both.
- **Named participants alone.** A join, cut or intersection with decoded
  participants was also tried on all bodies; where the item's history state
  changed only bodies it names, that is not tried (on all bodies the
  operation gives those the same and must leave the others as they are),
  which took 30 s a definition on the 14 000-face bodies.
- **No inverted-solid check in booleans.** OCCT checked each solid of a
  boolean for being inverted by building a point classifier of all its
  faces on one thread; MitCad's solids are oriented, so the check is off
  (`SetCheckInverted(false)`).
- **A pattern's consecutive cuts in one operation.** A pattern of features
  cut each place (a feature at one of the places a pattern of patterns gives
  it) with its own copies: a pattern of a hole and of a circular pattern of
  21 of it, 28 times along an axis, was 44 cuts of 28 copies each from a
  body of 4 000 faces (more than a minute). With Identical and Optimized,
  consecutive places that cut the same bodies are cut together with all
  their copies (10 s, and the pattern matches its state).
- **Probes in one call.** Probing a sketch's regions against the next
  states ([*What the history settles*](f3d-history.md#what-the-history-settles)) crossed each body with one segment
  per region and side, each call setting up every face the segment reaches
  (its intersector and the classifier of its wires: 1.5 s a probe on a body
  of 5 000 faces whose large faces hold hundreds of holes, 66 probes and
  98 s for one extrusion). `Kernel::segments_crossings` takes all the
  segments and sets each face up once.

What these designs keep: the 256-item design imports within the limit (213
items parametric, from 104–111; 106 inputs read, from 10–14); its fallbacks
included a rectangular pattern of a pin and its two roundings on 14 × 77
copies, whose second rounding the geometry kernel cannot end at a vertex on
copy 146 (its definition with the read axis takes 71 s to fail; the
optimized option's face copy replays it since, see *Pattern and mirror
objects*), and still include a cleanup
cut whose boolean OCCT gets wrong (the cut of its decoded profiles leaves
the body 2 mm³ larger where the file removes 31 mm³), and three splits
whose tool is not decoded. The 116-item design gets further (69 items parametric, from 62;
the pattern above and six joins and roundings after it now replayed) but
still reaches the limit near its 50th item: its joins and roundings on the
5 000-face body take 20–60 s an item (OCCT's general fuse, its checker on
the whole result and the face merge after it), and three joins whose
decoded definitions OCCT leaves invalid try their other definitions.

A fourth round, on the 116-item design (stack samples of the import's
threads, the trace of every item):

- **Faces measured once.** An extrusion up to a face looked the face up on
  each body of the definitions it tried (`refs::resolve_face_where`,
  `face_resolved_uniquely`), and each lookup measured the area of every
  face of the 5 000-face body (`Kernel::faces`, one face after another):
  88 s for one extrusion, which then fell back because its time was over.
  A shape now keeps its faces' kinds and areas once measured, measured on
  all cores (`Shape::face_measures`, geometry); the extrusion takes 6–9 s
  and is parametric.
- **A rounding's edges mapped to faces once.** After OCCT failed a
  rounding as asked, the retries mapped the whole body's edges to faces
  for each selected edge (`faces_at_edge`): 15 s of a rounding of a few
  dozen edges on the large body. The map is made once per try.
- **Checks only where the body changed.** A boolean whose targets the
  checker found valid checks only the faces it changed and those meeting
  them at a vertex, and counts the shells' closure, orientation and
  connection over the whole result (`is_valid_where_changed`,
  `docs/architecture.md`); a join near a few faces of the large body
  checked about 200 of its 5 000 faces. Booleans, roundings, chamfers and
  the bodies built from the file say when the checker found them valid
  (`Shape::checked_valid`).
- **The optimal box on all cores.** An extrusion through all asks for the
  box of the bodies; the box of each new body was the particle search over
  every spline face on one thread (3 s on the large body). The faces'
  boxes are now found on all cores, the same box.
- **A face merge that cannot concatenate a chain keeps it.** OCCT's face
  merge after a boolean (`ShapeUpgrade_UnifySameDomain`) threw "Courbes
  non jointives" when the p-curves or curves of a chain of edges it merges
  did not meet within their vertex's tolerance, and the join or cut whose
  boolean had given a valid result failed (two extrusions of the design,
  one of them its decoded definition). The port's patch 0110 keeps such a
  chain as its edges.

The design goes from 70 to 77 items parametric (27 → 34 inputs read) at
300 s on a loaded machine; its first component (57 items) now finishes
within the limit, and with the limit at 600 s 87 items are parametric (43
read). What it keeps: an extrusion whose decoded profile names curve
pieces the sketch's regions do not give cuts 3 % more than the file
(OCCT's cut of the right region, also without the far features: 2052
against 1985 mm³), a join that OCCT leaves invalid on bodies carrying an
earlier pattern's approximation (1.8 · 10⁻⁵ of the volume) before it is
tried on the history's state, a cut through all whose read side does not
cut (the other side gives the state), and the second component's items
after the limit. A 145-item design of the same round keeps its outcomes
(116 parametric) and no longer reaches the limit (261 s); its fallbacks
are roundings the geometry kernel fails with inputs as the file's
(mitcad#121) and a guide-surface sweep along a 720-face thread that OCCT
fails.

## Work beside the replay

The timeline's items are replayed one after another; with `threads`
above one the work that does not depend on the replay runs beside it
(mitcad#103), and the import is the same as with one thread:

- **Reading the file.** The design streams of every design of the file
  are decoded first (`mitcad_f3d::design::decode_streams`); only the
  chosen design's named inputs are then looked up in the bodies' history
  (`resolve_inputs`), its items on several threads (each item reads the
  history's blobs only, read once for all). That runs at the same time
  as the reading of the bodies' history (`StoredFile::new`): which states
  hold the same bodies, so that the same bodies are kept once each, and
  the conversion to the neutral model of the bodies of the states the
  replay asks for first, on several threads; the other states' bodies are
  converted when they are asked for ([*Only the states asked for
  converted*](#only-the-states-asked-for-converted-mitcad675)) and
  released once the replay has gone past them ([*The history's bodies
  converted when asked for*](#the-historys-bodies-converted-when-asked-for-mitcad5976)). The
  two share the threads half and half. On a large design of the private
  corpus reading took
  about 140 s on one thread (80 s finding the inputs, 60 s converting);
  with eight threads about 20 s. An item's inputs are looked up in one
  named history state at a time (the state before the item, then up to
  24 earlier ones per blob, until each input is found): naming all of
  them at once on every thread ran the largest design of the backup
  corpus out of a 4 GB limit before the import began (an allocation of
  Rust's, which ends the process, mitcad#132). A named state is shared
  (mitcad#246): the items and threads that look in it take one naming
  while it is kept, the two or three states used last are kept, the
  whole circles the circle seams read after the items are taken when
  their states are named, and a fillet's face selections name the
  earlier states one at a time. Naming each state only once would mean
  keeping about twelve states of a large design, half a gigabyte more at
  the import's peak ([History states named once](../../../docs/performance.md#history-states-named-once-mitcad246)).
- **The first state's large bodies healed while reading** (mitcad#245).
  The replay's first item asks for a history's oldest state with bodies,
  and healing its large bodies took as long as reading the file. The
  conversion of a history blob therefore converts that state first, and
  each of its bodies of 1 000 faces or more (largest first, 100 000 faces
  in all) is healed on a thread taken from the converting ones
  (`mitcad_import::Share`; at most half of them, while the conversion
  goes on with the others: `in_order_sharing` starts an item only on a
  thread left) while the rest of the file is read. The healing is the
  replay's build of that body: from the same data, without a base (no
  older state has the body), keeping what its heirs take (which leaves
  the body as it is; what it kept is handed on only when the body has
  heirs), measured as a body built ahead. Once the file's variants and
  bases are known, the body goes to its variant as a build in progress or
  built ahead (`StoredFile::take_early`); a try asking for it waits for it
  and ticks the watchdog with its progress, and its thread counts in
  `abandoned_imports()`. A body that does not build, or whose variant is
  not the converted one, is left to the replay. With one converting
  thread nothing is healed while reading. So are the large bodies
  without a base of the first five states the replay asks for by the
  timeline, those its first item builds ahead
  ([mitcad#676](#the-first-states-large-bodies-healed-while-reading-mitcad676)).
- **The history's bodies built ahead.** When the replay asks for a
  history state, the bodies of the next four states that it asks for by
  the timeline (items' states and starts, mitcad#642) and has not built
  yet are built (healed) and measured on other threads
  (`F3dGeometry::build_ahead`, `mitcad-ffi`): the replay finds them
  built when it comes to them (the same bodies; a shape keeps what it
  measured of itself). A try that asks for a body being built ahead waits
  for it and ticks the watchdog while the build makes progress, so a
  build that does not return still looks hung; the threads count in
  `abandoned_imports()`. Bodies built ahead that no try took are dropped
  with the states behind the replay when memory gets tight. On the large
  design above, building two bodies of 15 000 and 23 000 faces took the
  first item 142 s on one thread.
- **One budget.** The workers that evaluate definitions ahead and the
  threads that build bodies ahead take their threads from the same
  `Options::threads` (`Progress::helper`: the import's own thread is one of
  them), and none starts while the process uses half of its tightest
  memory limit or is low on memory.
- **Planar faces kept per body.** Every sketch looks for its plane among
  the planar faces of all bodies (`refs::planar_faces`); on bodies of
  thousands of faces that took seconds per sketch (12 s on a body of
  23 000 faces, where most of a 256-item design's time went to its 73
  sketches). An import keeps the planar faces it found by the body's
  version (`refs::KeptPlanes`), which names one shape, so a sketch finds
  them again until the body changes. This is quicker with one thread too.

Coverage runs before and after these changes, at the same time with six
threads (time limit 300 s): `MITCAD_F3D_CORPUS` 575 s → 520 s in all
(1.11×, the slowest designs 1.08–1.39×), the backup corpus 4759 s →
3287 s (1.45×; the 256-item design above 1005 s → 341 s, others up to
3×). The reports with one and with eight threads are the same except
where a time limit decides (`MITCAD_F3D_CORPUS` 47 of 48 identical,
the backup corpus 318 of 325, each difference first at an item whose
time ran out or in the time-limited final comparison).

**Why the items are not replayed in parallel.** A profile of the five
slowest designs of each corpus (four and eight threads, time limit
300 s, before the changes above) kept 1.0 to 3.1 cores busy (mostly 1.4
to 2.3). Evaluating definitions took most of the time of the corpus
designs (the workers' share), finding fillet and chamfer edges 10–30 %
of the fillet-heavy ones, sketches up to 70 % of one large design
(the planar faces above), building the history's bodies up to 240 s of
another, and reading the file up to 140 s. Replaying independent items
at the same time would need items that neither read nor change what an
earlier one changes. Most designs are one component (in the slowest
ones 62–100 % of the items with a state change the same component), and
most of a part's items change the same body. Counting only the bodies
each item's state changes (an item reads at least those; a join or cut
with all bodies as participants reads more), the longest chain of
dependent items holds 42–66 % of the items' time on the slowest corpus
designs (a bound of 1.5–2.4× at best); with the items without a state of
their own (sketches, construction geometry, which find their planes on
the bodies) as dependencies of what follows, the chain is 82–100 % of
the time. A speculative item would also have to
run on a copy of the document and the importer's state (report, history
cursor, alternatives, sketches) and be replayed into the document as
the definitions evaluated ahead are, and the features' uids and
topological names of later items depend on every earlier item's. So the
replay stays sequential, and the work beside it runs ahead instead.

Not done: finding the fillet and chamfer edges of several history
states at once (10–30 % of the time of fillet-heavy designs). The search
asks the stored bodies' boundary index (`Kernel::boundary_distances`),
which keeps the projections it set up between calls; asked in another
order on other threads, the same answers are not assured, so it stays on
the import's thread.

## A bin of 372 patterned ribs (mitcad#658)

After mitcad#642 the bin (`b832916a`) took 75 s to import (80 s to open
in the application); now 41 s (45 s), with one item more parametric. In
the order of their cost:

- **No look ahead past an item's own state.** The look ahead for an
  item's definitions (the regions an extrusion's next states change, the
  ranking of its definitions by the volume they change, the combines and
  patterns the history guesses: `Importer::lookahead`, `rank`) ends at
  the item's own state where the history names it: the states after it
  are the later items'. The extrusion right before the pattern built two
  of the copies' states (bodies of 5 200 faces) for them, 7.7 s of its
  7.7 s; now 0.02 s. A fillet's edge guesses still look past it while
  the item's own state lost no edges.
- **The faces a change made, measured near it only.** Which faces of a
  result its bodies before did not have (`new_faces`, the geometric check,
  a body's distance from a stored one, the measured deviations) and the
  volume the changed faces bound (`changed_volume`) compare each face
  with the faces before it by surface kind, area and centre; every face
  before it was integrated for that, thousands on a large body (5 s a side
  for the last extrusion's measured deviation). Only the faces whose
  boxes (kept with each shape, `face_boxes`) hold the centre of a face to
  compare are integrated now, on all cores; the result is the same.
- **An extrusion on its state by its faces.** The cut down the wall came
  within the tolerance of its state only (volume 6.1e-4 off) and tried
  eight more definitions on the body of 8 000 faces (11 s) before taking
  the first; its faces lie on the file's, and the changed faces account
  for the volume, so it is taken at once ([*The history as the
  reference*](f3d-history.md#the-history-as-the-reference)). Its own
  boolean (an intersection with the walls of 372 ribs, 8.8 s, most of it
  in OCCT's pave filler) is the costliest step left: an intersection
  removes everything outside its tool, so no part of the body can be left
  out of it.
- **A body's lumps are cut one by one** (`features::base`, reference/solid-features.md
  *Extrude*): the last cut, into a combined body of 18 lumps, made 18
  bodies where the file keeps one, measured that result for 10 s and fell
  back; it is parametric now (0.2 s).
- **An item that does not translate is not tried again from its last copy
  but one** ([*The history as the reference*](f3d-history.md#the-history-as-the-reference)):
  the pattern, whose path is not decoded, built that state's body of
  8 000 faces (6.6 s) for nothing.

What is left: reading the file (9.5 s; converting the bodies of all 389
history states, 372 of them the pattern's copies, which the replay never
asks for; 2.1 s since [mitcad#675](#only-the-states-asked-for-converted-mitcad675)), the pattern's fallback (6.3 s, building its state's body of
8 000 faces), the cut's boolean above, and a combine that falls back
(3.8 s) because 31 of its 48 tool bodies are bodies the file no longer has
(copies of a larger grid, before a parameter made the grid smaller).

## Only the states asked for converted (mitcad#675)

Reading a file kept one body per distinct body of each history blob by
converting the bodies of every state of the history to the neutral model
and comparing each state's with the state after it. On the bin above that
was 8.3 s of its 9.5 s of reading (and most of its 4.7 GB peak): the path
pattern makes two operations per copy, and every state's body of about
7 000 faces was converted, in 760 states (389 distinct), though the
replay asks for 18.

The distinct bodies are now told from the history
(`mitcad_f3d::history_states`), with the same answers as converting and
comparing them:

- **What an operation changed, as the conversion reads it.** Rolling one
  more operation back changes only the entities of its bulletins. The
  conversion reads a record's type and its fields past the entity header,
  follows only the pointers there, and never reads an attribute; so an
  entity whose two records agree in all that, or that no record but an
  attribute points at past the attribute field, changes no body. Each
  copy's second operation changes only the attributes of eight edges and
  the edges' attribute pointers: its state is the state before, without
  converting anything.
- **The bodies the changed entities belong to.** A body none of whose
  entities (all its pointers reach, past the attribute field) is among
  the changed ones is the same as before.
- **The others side by side, first faces first.** The two states' bodies
  are converted up to 16 faces and 64 edges (`convert_body_prefix`; one
  face of the bin's floor has thousands of edges round the ribs), then
  eight times as many, until they differ or both are whole. A
  conversion only appends to the body's lists, so lists that differ as
  far as both go differ in the whole bodies too. An operation's new faces
  lead their shell's list, so a copy's state differs from the one before
  in its first vertex: about 0.5 ms a state.

Then the bodies of the states the replay asks for by the timeline (the
anchors of [*Work beside the replay*](#work-beside-the-replay)) were
converted on the converting threads, and any other body when it is first
asked for (a look ahead, a retry from the state before an item, the
healing base of a state asked for). Since mitcad#5976 only those of the
states it asks for first are converted while reading, the others when
they are asked for, and released behind the replay ([*The history's
bodies converted when asked
for*](#the-historys-bodies-converted-when-asked-for-mitcad5976)). Whether a body not converted has the
faces to reuse healed ones, which decides whether its base's build keeps
them, is told by converting its first 256 faces. The history's ASM data
stays in memory for these conversions (`StoredFile::sources`).

On the bin (release build, quiet machine, load about 2, medians of 3):

| | before | now |
|---|---|---|
| CLI import (`mitcad-cli import-f3d`) | 40.9 s | 33.5 s |
| app open, to the first frame showing the design | 44.8 s | 37.4 s |
| reading: bodies converted / inputs found (at the same time) | 8.3 / 1.2 s | 0.9 / 1.2 s |
| replay / appearances / display | 31.2 / 0 / 0.48 s | 31.2 / 0 / 0.47 s |
| bodies converted while reading | every state's (476 distinct) | 105 of the 476 |
| peak memory | 4.7 GB | 1.9 GB |

The items and bodies are the same, as are those of three other corpus
designs (`e3c34193`, `db73863f`, `b35176e6`).


## The first states' large bodies healed while reading (mitcad#676)

On the bin above, the path pattern is the fourth item, and its own state
(after its 372 copies) holds a body of 8 191 faces. The replay asks for
the states by the timeline, and its first item builds the bodies of the
next four of them ahead ([*Work beside the replay*](#work-beside-the-replay)):
the pattern's state is one of them. Its body has no base (the state
before the pattern has 37 faces), so it was healed as a whole, 6.7 s from
the replay's start; the three items before the pattern took 0.3 s, and
the pattern waited the other 6.4 s for the body before it evaluated
anything (it compares its definitions with that state). Of the item's
18.6 s, 12.1 s is its own evaluation.

The bodies of the first five states the replay asks for
(`first_asked`: the state its first item asks for and the four it then
builds ahead) are now converted first while the file is read, before the
other states asked for, and those of 1 000 faces or more without a base
are healed at once on a thread taken from the converting ones, as a
history's oldest state's are (*The first state's large bodies healed
while reading* above; `StoredFile::heal_first_asked`, within the same
100 000 faces). A body's base is the same body in an earlier state the
replay asks for, so the bases of these states' bodies are known from the
states up to them alone; a body with a base is left to the build ahead,
which takes the faces it shares with its base as healed there. The
healing is the replay's build of the body (the same data, no base), and a
try that asks for it waits for it as for a body built ahead, so the items
and bodies stay the same.

The healing starts while the rest of the bodies are converted and the
inputs are found (1.1 and 1.4 s at the same time on the bin), instead of
at the replay's start, so the item waits that much less; the rest of the
healing still came before the pattern's evaluation, until
[mitcad#701](#an-items-own-state-asked-for-when-first-needed-mitcad701).

## An item's own state asked for when first needed (mitcad#701)

An item whose state the history names asked for that state's solids
before it tried anything (`Importer::verified_at`, and
`tried_from_own_start` for the copies of a pattern), so the bin's path
pattern still waited for the rest of its body's healing (about 5 s)
before its own evaluation of 12 s began. The state is now asked for when
the item first needs it (`Target` in `lib.rs`, passed to `try_state`):

- **After the first definition was evaluated**, whatever came of it: a
  result is compared with the state, and the definitions after the first
  (with the workers that evaluate them ahead, which start only once the
  first was rejected) begin as they did when the state was asked for
  first. The healing on its thread ahead and the first evaluation overlap.
- **Before that, where the item reads the state anyway**: an extrusion's
  translation (its change and new body), the bounds of extrusions' prisms
  (`feasible`, only where a candidate's prism bounds its change), the
  ranking by predicted volumes (`rank`), a fillet's or chamfer's edge
  guesses, and the guesses of patterns, mirrors and combines without
  decoded inputs (`history_change`). These items wait as before. A
  pattern with decoded inputs, such as the bin's path pattern, reads
  nothing of its state before its first evaluation.

The ranking, the look ahead and the order of the definitions are those of
before, and the state's solids are the same, so the items' verdicts and
bodies are too. Two things keep it so:

- **The item's time.** The time the state still takes to build (or to
  wait for the build ahead) is left out of the item's time: the history
  times the building of the item's own state (`Oracle::watch`), and the
  item's clock and deadline move by it, as when the state was asked for
  before the item's time began.
- **A state that does not rebuild.** That was known before anything was
  tried, and the item was taken unchecked. Now it is known only once the
  state is first asked for: nothing of the try is kept (the document is
  undone, and what the try noted, the item's definitions offered, its
  untranslated cause, the kernel's failures and the recorded deviations,
  is as before it), and the item is taken unchecked as before. The first
  definition is then evaluated once in vain, and a state not asked for
  during the try is asked for at its end, to tell whether it rebuilds.

The bodies are still built ahead as before: when the replay asks for a
state, the next four states it asks for by the timeline are built ahead,
so the healing of an item's own state is under way when the item begins
(on the bin since the file was read, mitcad#676).

## Documents of an assembly imported side by side (mitcad#2449)

A reported assembly package (an `.f3z` of 83 designs: the top design and
its documents, several levels deep, 59 documents referred to) took 438 s
(Linux, release build, `--threads 4`), nearly all of it in the documents'
own imports, one after another. Each document is imported once per
import (mitcad#229): of the documents placed several times (the gears
five times, the standoffs four), the trace has one import each and
"again, imported before" for the others. The import's own times
(`MITCAD_IMPORT_TRACE`, the report's `references[].seconds`): the shell
document 220.6 s, of which its base 181.2 s (Fillet8 91.7 s of the wall
clock before it falls back, Chamfer3 31.3 s, R-Pattern2 14.0 s), the
motor 68.3 s (its planetary gear set 55.3 s, of which a ring gear
34.8 s), the blade assembly 30.9 s, a sensor board 18.3 s, the lower
blade 15.9 s; the top design's own replay a few seconds.

**What keeps it serial.** The documents a design refers to are imported
before the design is replayed (`Document::load_references`,
`core/ffi-imports/src/f3d_references.rs`), outside the import's watched tries,
and each in a document of its own (`import_reference`: a new model
document with its own kernel calls on its own shapes, its own import
thread and watchdog, its own progress). They share only:

- the resolver, which learns the reference folders as it finds
  documents: kept serial, in the design's order (it is fast);
- the cache of the documents imported (`ReferenceCache`,
  `mitcad_import::reference_cache`, tested in `core.import-replay`,
  mitcad#4444): a document two others refer to is imported once and
  waited for by the other;
- the design's stop request (the monitor), which is only read.

What must stay serial: the filling of the design's components from the
imported documents and the design's own replay (they change the one
model document, in the design's order, and give its ids and names), and
a document's own timeline. The order the occurrences are read in does
not matter: the entries and the fills are made in the design's order
whatever import ends first.

**Now** the documents the opened design refers to are imported side by
side, as many at once as the import's `--threads` (`threads`; one: one
after another, as before), each document's own references in its thread
one after another, so that no more imports run at once. A document
another thread is importing is waited for; designs that refer to each
other, imported from two sides at once, would wait for ever, so the
cache keeps what each import waits for and refuses the reference that
would close the circle as one that refers back to a design being
imported, as a document on the import's own stack is refused. The
resulting design is the serial one: the test
`cli.import_f3d_references_threads` imports a synthetic package with four
threads and again with one and compares the designs with `mitcad-cli diff`
(components, occurrences and their placements, features with their ids,
names and light bulbs); on the reported package the diagnosis script
`tools/cli/f3d-reported-package-test.py --compare-serial` (run by hand,
mitcad#2738) does the same and compares every document's outcome.

On the package, in one run of the test (Linux, release build, a loaded
machine): 325 s with four threads, 508 s with one (the serial import of
an earlier run, less loaded: 438 s); the shell document, whose own
documents come one after another in its thread, is the longest at
250.8 s (its base 209.1 s). The two imports gave the same design
(components, occurrences, placements, features, ids, names, light
bulbs) and the same items in every document; one item fell back in both
for another reason (its time ran out in the serial one, which the
comparison leaves out: the reasons of an item whose time runs out
follow the machine's load in either import).

Not run side by side: the deeper levels (a document's documents), and
the import's memory guard measures the whole process, so documents
imported together leave less memory to each (an item that would run low
takes the file's bodies, as before, and says so). From the tight share
of memory on (70 %) the next document waits until one being imported
has ended or the memory has come down (mitcad#5892,
`mitcad_import::memory_guard::room_for_another_import`): the application
imports with up to eight threads, and as many documents at once each
read their file's bodies and replayed beside the others.

## The reported package's slowest steps (mitcad#2966)

The same package imported in the import lab with the import's own trace
(`MITCAD_IMPORT_TRACE`, each item's time and `item document:` line, the
report's `references[].seconds`), one thread (`--threads 1`, so that each
time is the step's own): 535 s, every document's items parametric or
items without geometry, no fallback. The documents: the shell 170 s (its
base 123 s), the sensor plate 58 s, the motor 44 s, the blade assembly
44 s, the electronics stack 16 s, the lower blade 14 s. No profiler was
needed: the trace names each step's parts.

| | document / item | time (wall, CPU) | why |
|---|---|---|---|
| 1 | base / Mirror2 | 38.7 s, 31.3 s | tried first from the state before the 32 operations it made; its mirrors of features fail (a joined mirror of features is refused, the other builds an invalid shape: 2.9 and 3.0 s); then 8 other definitions of two earlier cuts it mirrors are tried, each by editing the cut, which evaluates every feature after it again (2.3 to 4.3 s each, 26.7 s together), and all 8 change the bodies. From the state right before it, the mirror of the body matches in 2 s |
| 2 | base / PathPattern1 | 25.1 s, 13.6 s | the read definition copies every element of the inner pattern along the path (7.9 s; the file copies its second element only, mitcad#2710), then the guess of that element alone matches (5.4 s); both are OCCT cuts of each copy in a body of 819 faces |
| 3 | base / Extrude22 | 11.4 s, 5.4 s, skipped | an extrusion that repeats an earlier cut and changes nothing in the file (mitcad#2711): its translation builds 16 history states' bodies (4.6 s) for the faces its extent may end at, then about 20 definitions fail at 0.2 to 0.5 s each (each cuts nothing) |
| 4 | base / Fillet5 | 9.8 s, 8.5 s | OCCT's rounding of its edges on a body of about 800 faces: the edges at once (3.4 s) and set by set (2.9 s) give corner faces 0.37 mm off the file's; the third definition, the same edges in another order, agrees |
| 5 | sensor plate / PCBHole3 | 7.6 s, skipped | one of 12 holes of the board (3.0 to 3.9 s each, 47 s together) that the file's history shows changing nothing beyond 6.5e-5 mm (the board's body already has the hole): the hole evaluated on the board of 2 626 faces (1.2 s, it cuts nothing), the file's state built (0.9 s), the material the next state removes searched (0.5 s, none), the states compared (0.2 s); this one also again on the file's exact state |

Fixed (1 and 5), and what a fix of the others needs (none of them is a
change of the import's outcome):

1. **Fixed.** An extrusion's other definition, tried for a later mirror
   or pattern of it (`Importer::with_other_profiles`), is first evaluated
   with the timeline marker just after the extrusion
   (`Importer::changes_own_bodies`): only the extrusion is evaluated again,
   the features before it come from the cached results, and its solids
   there are compared with those of its current definition. One that
   changes them is not edited in (the features after it are not
   evaluated); the document is left as it was by undoing the two steps,
   the features after it again from the cache. On the package the 8
   alternatives took 2.7 s instead of 26.7 s (each 0.25 to 0.45 s), all 8
   still changing the extrusions' bodies; Mirror2 17.8 s of the wall clock
   (14.3 s CPU) instead of 38.7 s (31.3 s), on another run 10.4 s. Test:
   `core.import` (`a_pattern_gets_the_extrusion_profiles_it_copies`, a
   variant with a feature between the extrusion and the pattern).
2. The record of which element of the inner pattern a pattern along a
   path copies (not decoded): with it the definition that matches is the
   read one and comes first. With four threads the two definitions are
   evaluated side by side (11 to 13 s of the wall clock).
3. The file's flag of an operation that failed (not decoded): an item the
   history shows unchanged can still be parametric when a definition
   changes the bodies within the geometric tolerance (mitcad#343), so the
   history alone cannot skip its definitions.
4. The order OCCT blends the corners in is the edges' order; the order
   that gives the file's corners is not decoded, so the definitions are
   tried as ranked.
5. **Fixed for the holes in the board's openings.** Before its
   definitions, a simple hole of a decoded depth is checked against the
   bodies of its start face's component (`empty_holes.rs`): points along
   its axis, both ways from where it starts as far as its depth and tip
   reach, each outside the body and no face nearer than the radius whose
   ball covers the hole's slice about the point, less a micrometre at the
   wall (`ALLOWANCE`; the points are as close as that needs). The balls
   then hold the hole but that skin, so it meets no material; where the
   file's history also shows no change by it beyond the geometric
   tolerance (`change_within_tolerance`), it is skipped with the note it
   had after its definitions failed, none of them evaluated and no
   material searched for. The board's openings there are the holes' own
   size, their walls a tenth of a micrometre from the holes' (0.3249 of
   0.325 mm) and not cylindrical faces, so a test of round bores did not
   find them. The distances come from the kernel's index of the board's
   faces, made once and kept with its shape. On the package 8 of the 12
   holes took 10.1 s instead of 24.4 s (0.45 to 1.44 s each instead of
   3.0 to 3.4 s), the sensor plate's document 50.2 s instead of 58.0 s;
   the other 4 have the board's material on their axis on one side (the
   check goes both ways, as the direction a flipped hole is drilled in is
   not settled) and take their definitions as before. Tests:
   `core.import-replay` (`empty_holes::tests`: the points and the radius
   they need, the empty balls, the holes decoded).

The derived copies of the assembly's parts are hidden after the replay
([f3d-components.md](f3d-components.md), *Derives made in the design
around a document*), which costs no measurable time.

With both fixes, one thread: 527 s (535 s before; the nodes' load
changes such totals by tens of seconds: with the first fix alone, 495 s);
the base document 93.4 s instead of 123.2 s, the shell 126.7 s instead of
170.0 s. Four threads: 388 s beside a one-thread run on the nodes, 283 s
with the first fix alone (307 s before). The outcome is the same in each:
94 items of the top design, 44 parametric, 50 without geometry, no
fallback in any document.

On dev of 7.12.2026 (four threads, 295 s on the nodes): Fillet5 10.5 s,
PathPattern1 11.2 s, PCBHole3 8.5 s, Mirror2 8.2 s, Extrude22 2.9 s,
each with the same cause as above. The blade assembly's Delete Face,
which since mitcad#3108's prism check fell back (the matching cut before
it was not tried, [f3d-history.md](f3d-history.md), *Not tried*), is
parametric again in 0.4 s; no document has a fallback.

## Ribs rounded against a wall on a large floor (mitcad#4396)

A box's floor (design `7b638e0c`, and `e79e1d36`, an earlier version)
has ribs 3 mm thick standing against its walls; one rounding of 10
(item 69) rounds the twelve short edges where the ribs' tops meet the
walls. The rounding ends on the ribs' sides, which stop below its
section, so the geometry kernel cannot end it there (its narrow-face
and vertex steps fail). MitCad builds it with the end planes continued
past the narrow faces (`ended_on_end_planes`, `fill_overflow`), as the
file has it (the item is verified). It came in parametric or fell back
on the item's time from run to run: 54 to 60 s of its 60 s.

A sampling profile (gdb, one sample a second) put a third of that time
in `fill_overflow`'s tries: each region it tries, past a face's far
edge, was cut out of the whole floor, and the geometry kernel set up
the floor's 900 faces (400 of them a dozen modelled threads', a turn
each) again for every region. Every region lies within the face's box
(`near`: `side_of` and `side_holding` keep to it, and the boxes past
the rims hold ends of the face's own edges, as far from them as `near`
reaches), so the floor is cut to a box round it once per face and the
regions are tried against that part: the same spaces, a part of a few
dozen faces set up for each. Where that part cannot be cut, the whole
body is used as before.

On the nodes (the design three times and the earlier version once, in
one batch): item 69 48 s instead of 54 to 55 s, the earlier version's
32 s instead of 40 s; the outcomes and
the final bodies the same. The rest is the end planes' cut of the whole
floor and the merge of its faces after it (a sixth), whose named result
the dressup goes on with, and the floor's volume, measured on each new
body for the size below which a piece is taken for nothing (a tenth).
Test: `f3d.corpus_designs` (the two designs' row files in
`tools/cli/f3d-designs/`).

Two thirds of that profile's samples were in the rounding of all twelve
edges at once with every way round a failure, which comes only after the
groups one by one (`groups_one_by_one`, the rib tops being far apart)
gave up. In a later bundle check, with the groups' numbered edges found
where they lie (mitcad#4450), the first definition still ran past the
item's 60 s on the check's loaded machine, while the per-chain definition
(twelve one-edge roundings) builds and is verified in about 19 s: the
groups one by one still gave up. `edge_lying_where` looked for a later
group's edge only among the edges between the faces its name names, and
the ways past narrow faces rebuild the body by booleans (the end planes'
material cut away and joined again), so that the wall an earlier group's
rounding ran onto, which the later groups' edges lie on too, may come
out under another name. Where no edge of its name lies there, it now
takes the edge lying there among all the body's edges: two edges of a
valid body do not lie in one place, so that is the input's edge, left
where it was by the earlier groups. That is the most likely cause found
from the traces at hand (no new run); the same design rows test it.

It did not settle it. The design checked alone on the branch with that
change and the current dev (the corpus check in a development build)
still fell back: the first definition gave way at its share and was cut
short at 59.9 s, and the per-chain definition, started at 20 s, had not
finished when the item's time ran out at 60 s (it built in 18.75 s in
the same kind of run before). In release builds on the nodes the
per-chain definition builds in about 2 s, while the first definition
took 31 to 60 s from run to run: the twelve rib tops at once take ten to
thirty times as long as the twelve one by one, so the groups one by one
still give up somewhere. The trace did not say where: only chamfers
printed `dressup-trace:` lines. A fillet whose edges fall into more than
one group apart now prints each step of the groups (one of a kind alone
and all together at their exact size, each group one by one with the
edge not found or the error it failed with, all of them at once with
every way, and the step a cancel stopped), each with its time, so the
next check's trace of the design says which group gives up and why.

That trace (the corpus check in a development build): twelve groups;
the first alone at its exact size built in 0.68 s, all together failed
in 0.38 s (the geometry kernel cannot end the rounding at a vertex of
one wall's rib tops); one by one, groups 1 to 4 built in 0.66 to 0.72 s
each, group 5 took 8.40 s and group 6 failed after 3.98 s ("wider than
the face beside its edge ... cannot meet the faces beyond it", the end
planes finding no ends on a body of 902 faces), and the rounding of all
twelve at once with every way then ran until the item's time cancelled
it after 58.85 s. Groups 4 to 6 are the three rib tops of one wall.

Two tries that did not settle it, both taken back:
- Each group's result tidied before the next group (`canonical`, then
  `join_same_surfaces`, as the fillet tidies its own result): each tidying
  took 0.01 to 0.12 s, and group 5 still took 7.96 s and group 6 still
  failed.
- The groups in the order the file lists their edges: on the box, that
  order's fourth group (the rib top at 245 mm on that wall, the one the
  file's rounding fits only within 0.016 mm) failed in the same way, though
  it came first on its wall. On another design (`36f79fb9`, Fillet44, two
  groups) the other order left three of the new faces 0.645 mm off the
  file's, so its definitions were no longer verified and its inputs were
  inferred. The groups apart give the same body in any order only where
  their roundings really do not touch, and the body's order is the one
  the designs were checked with.

In that check the box's item was verified after all, at 59.4 s of its
60: the rounding of all twelve at once with every way failed after
53.8 s, and only then did its last step, the faces' cut-outs cleared
and put back (`over_cutouts`, mitcad#311), build it. The one rib top that
fails rounds over a cut-out of its faces: it needs that step, which a
feature of its own for that rib top gets too. So `groups_one_by_one`
now builds a group the geometry kernel cannot build over the cut-outs of
its faces, as the rounding of all the groups at once does, before giving
up. The groups stay in the body's order with nothing tidied between them,
as before, so designs whose groups all build come out as they did. Each
group's trace line names the input's index of its first edge and says
when the cut-out step was tried and how it ended.

The send-back run of the corpus check (a development build) with that
change: on the box, groups 1 to 4 built in 1.1 to 1.2 s each, group 5 in
9.3 s, group 6 (the rib top at 245 mm) failed after 4.0 s and built over
the cut-outs in 6.0 s, groups 7 to 12 in 0.7 to 0.9 s each; the first
definition built in 27.3 s and the item was parametric in 43.1 s of its
60 (59.4 s before; the run's time ran out before the design's report). `36f79fb9`'s Fillet44 was verified
again, its groups in the body's order as on dev. Group 5's 9 s, the
second rib top of that wall rounded on the body the first one's end
planes rebuilt, is the largest part left.

## The trace's cuts of the final bodies limited (mitcad#4793)

With `MITCAD_IMPORT_TRACE` set, each final body whose face count agrees
with the file's and whose volume does not is cut against the file's body
both ways, and the trace prints the pieces of each outside the other
(mitcad#2930). Those cuts had no limit, unlike the comparison of the
final bodies beside them (10 s a body, 60 s in all, at most 300 faces),
and the designs test always sets the trace: on four designs of the
corpus the time after the replay grew from a few seconds to one or two
minutes, and some cuts ran out of memory.

The cuts now run under a monitor of their own (`refs::TraceCuts`): both
cuts of one body stop after 4 s, all the cuts of an import after 8 s,
and they stop as a tried definition does (a stop, the watchdog giving
the try up, the process low on memory) and when memory gets too tight to
evaluate definitions ahead. Bodies of more than 300 faces are not cut,
and none when the bodies are not compared at all (over the time limit,
stopped, low on memory). A cut that is stopped, runs out of memory or
fails is told in the trace in words ("material only in the replay not
known: the cut was stopped after 4 s, the trace's time for a body") and
the import goes on. Tests: `refs::trace_cut_tests`. Since mitcad#5394
each stop names itself (`refs::CutStop`): "the import was stopped or
memory got tight" stood for all of them before, also for the memory share
at which the work done ahead stops (60 % of the limit), and read as an
import stopped though it went on.

## Tests of single designs over five minutes (mitcad#4857)

Five tests of one reported or backed-up design each ran over five minutes
in the bundle checks (`cli.f3d_relationship_slides_inside_copy`,
`cli.f3d_reported_spring_generator`, `cli.f3d_relationship_contexts`,
`cli.f3d_reported_context_texts`, `f3d.sweep_carried`). Their designs were
imported with the stored releases 0.82.0 to 0.89.0 on the cluster nodes
(the import lab, traced, release builds at idle priority; the checks build
Debug and run beside other tests, so their times are two to three times
these). What took the time:

- **Filling the components of other documents** (`prefill.rs`), after the
  documents are imported and before the design's first item: for the
  design with ten documents 89-96 s of its 170-195 s in 0.82.0-0.86.0,
  128-183 s of 254-312 s in 0.87.0-0.89.0 (the fixes for occurrences
  inside copies, mitcad#4025, mitcad#4094, mitcad#4305, place more of them),
  and 45 s of 132 s for the design with five documents. Two parts:
  - Each of some 320 occurrences inside the copies was placed at its
    captured position by a step of its own (`set_occurrence_transform`),
    and each step checked and recomputed the whole design with every
    filled component. `Document::set_occurrence_transforms` places them in
    one step with one recompute, each checked as one at a time checks it,
    in their order (a later one sees the earlier ones placed, the members
    of a rigid group move with a member); those it cannot place come back
    with why, the warnings as before. The design's own occurrences at their
    last captured positions are placed so too, in runs between the grounded
    ones that are freed and grounded again. Tests:
    `core.model.assembly` (`occurrence_moves_4857_tests`).
  - Each copy of a document evaluates all of that document's features
    again in the design, though the document's own import evaluated them:
    a document whose occurrences the captured positions arrange in two ways
    inside is copied twice whole, and a component a copy holds several
    times gets a whole copy of its own (`Document::make_unique`); an offset
    of 8 of 88 faces took 7.7 s four times in 0.89.0. The results of a
    feature are named by its uid, so a copy cannot take the source's
    results; this is left to a follow-up.
- **The final comparison of each document's bodies**: every document the
  design refers to compared its final bodies with the file's surface by
  surface (up to 10 s a body, a minute in all) and the design's import
  then kept only its counts, its bodies paired with the file's and which
  match by volume. The documents are now imported with their final bodies
  compared by volume only (`no_compare`, `f3d_references.rs`); the design
  itself is compared as before.
- **The tests' own steps**: the spring generator's test opened the
  imported design ten times (`info` and nine `run --open` of a parameter
  change) and the vise's test nine times, and each opening recomputed the
  whole design before its change, the change then only the features that
  read its parameter (the cache follows what each feature reads). They
  now share one result store in the work folder (`--result-store`): the
  first opening evaluates and stores, the others restore; each change's
  notes give the store's counts and its step's time. `f3d.sweep_carried`
  checks two items, verified against the file's history as they are
  replayed; it imports without the final surface comparison it does not
  look at (`--no-compare`, 31 s of the release import).
  Since mitcad#6052 each of the two opens the imported design once, all its
  changes in one `run`, each taken back before the next, and the opening
  takes the import's own results (`import-f3d --result-store`) instead of
  evaluating every feature again (21 to 26 s in the bundle checks). The
  changes that do not fit in 100 s run twice a day, on the design evaluated
  again (`cli.f3d_reported_context_texts_more`,
  `cli.f3d_reported_spring_generator_sizes`).
- **Not a cost of the tests**: from 0.87.0 to 0.89.0 the spring
  generator's traced import ran 85 s after its last item (46 s in all in
  0.86.0, 130 s in 0.87.0): the trace's cuts of the final bodies, which only
  `MITCAD_IMPORT_TRACE` runs and which are limited since mitcad#4793. The
  sweep design's items took the same time in 0.82.0 and 0.89.0 (101.7 s and
  106.8 s in all, the circular pattern 31 s of it); its rise in the checks
  came with the load of other tests beside it (mitcad#4853).

## Dressups that matched on their faces look no further (mitcad#4841)

A fillet or chamfer whose first definition comes within the tolerance of
its state only approximately looked on for a closer definition, up to
`LOOSE_RETRIES` more, wherever the difference was its own and not one the
bodies before it carried (`introduced`). On one design of the corpus
three items got slower between 0.86 and 0.89 that way:

- A chamfer's first definition lay on its state by its faces (every new
  face on each side within 0.01 mm), and the search evaluated five more.
  The fifth failed at its size, past the narrow faces and on the end
  planes. Its try with each edge at a corner apart then left the body
  open, so the error went on to build the whole chamfer twice more, with
  the other two corner types, only to say which corner type builds it
  (mitcad#1238). That made 28 s, three rounds of about 9 s. The first
  definition was taken in the end.
- A rounding's first definition matched within 3.3e-5. That now counted
  as its own difference, because the bodies before it carried less than
  in 0.86. Three more definitions gave the same faces, and the first was
  taken (7 s).
- A rounding of four edge groups apart: one group failed on its own with
  every way and over its cut-outs. The rounding of all the groups at
  once with every way then ran until the definition's share was over
  (17 s).

Now a fillet or chamfer that is the first of its item to come close, and
whose faces the change check found on its state (`Taken::on_state`:
every new face of the result and of the file's operation on the other
within the geometric tolerance, not even a corner patch off,
`geometric::lies_on`), is taken without looking further
(`settled_by_faces`). The trace says "its faces on it within the
geometric tolerance: no closer definition looked for". A rounding whose
corner patches lie off still looks on, and extrusions keep their own
faces check (mitcad#658). In the geometry kernel, a group of a rounding
that fails on its own with every way and over its cut-outs now ends the
fillet with its error (`groups_one_by_one`): the groups do not meet, so
all of them at once fails there too.

The design's three items on today's dev (the import lab, the import's
clock): the chamfer 1.0 s (0.86: 12.4, 0.89: 33.3), the rounding of four
groups 6.8 s (6.6 and 27.7; its third definition builds and is taken, as
in 0.86), the other rounding 3.5 s (2.8 and 10.4). The replay up to the
last item took 42.8 s (0.86: 63.2, 0.89: 93.5, other nodes). With
`MITCAD_DRESSUP_TRACE` set, the ways round a kernel failure now trace
each of their steps with its outcome and seconds: each retry of the
kernel (`dress`), each try past the narrow faces, the chamfer's end
planes, and its corner-type tries for the words. Tests:
`geometric::tests::on_its_state_only_with_no_face_off`, and the
`settled_by_faces` checks in `profile_tests`.

## The sweep design's test replays up to its last checked item (mitcad#4951)

`f3d.sweep_carried` checks two items of one design (`db73863f`, #19 and
#137) and reads a third, C-Pattern1 (#138), whose start is the base feature
after #137. Its import replayed the whole timeline of 145 items. With
`--no-compare` (mitcad#4857, above) it still ran over five minutes: 315 to
580 s in the bundle checks from bundle-dev-907 on (14.12.2026), against
210 to 330 s before, and its processor time tripled there (1420 to 2750 s,
against 430 to 550 s).

The bundle check's own report of the import (the test's `report.json`,
a Debug build with 8 threads beside other tests; no run of its own) times
the items:

| Items | Seconds | |
|---|---|---|
| #143, Fillet6, radius 0.5 round the thread's chamfer cone | 90.7 | fallback: its first definition leaves a face whose outline crosses itself, its other definitions ran out of the item's 60 s, its retry on the file's exact state failed |
| #138, C-Pattern1 | 30.9 | parametric |
| #87, Fillet5 | 18.4 | parametric |
| #137, Fillet5 (checked) | 14.2 | parametric |
| #130, a rounding that failed in the file | 7.8 to 11.3 | skipped: each definition is evaluated to show that none leaves the bodies as they were |
| the other 140 items | about 60 | |
| all items | 221 | |

The rest of the test's time (reading the file and building the 99 states
of its history, saving the design, the script's checks) is not in the
report. #143 was parametric since port patch 0910 (mitcad#343,
[f3d-rounds-3.md](f3d-rounds-3.md)). Now its definitions, evaluated in
parallel, take all of its time, and that tripled the processor time. The
check before had 467 s of processor time (bundle-dev-906, dev of
publish-dev-903 and ten branches), the check with it 1679 s
(bundle-dev-907, dev of publish-dev-902 with fix-4431, fix-4789 and
fix-4870); that check had mitcad#4833 in dev, the threads' whole faces.
The cause is traced in the sections below (mitcad#4987, mitcad#4969): on
the thread's whole faces the rounding of item 143 fails and falls back,
on its faces a piece a turn it is parametric in 1.5 s. Its retry on the
file's exact state failing too is mitcad#4993.

What changed in the test:

- **The replay ends with the last item its checks read**: the import
  replays the timeline up to an item (`last_item`,
  `mitcad-cli import-f3d --last-item`). The modelling items after it take
  the file's bodies without trying definitions, as after a stop
  (`Options::stop_at`), and the report's `stopped` and its warning name
  the first of them. The test stops after C-Pattern1. The six items
  after it, #143 among them (92.5 s of the 221), are not replayed. Its
  checks are the same, and an item checked or the next item with a feature
  it reads past the last item replayed fails the test.
- **The saved design is parsed small**: the script read the saved design
  (3.8 MB, nearly all of it the bodies the base features store) with
  `string(JSON)` some 160 times, and each call parsed the whole text. It
  now empties the bodies' data (one base64 string each) first.

The replay up to C-Pattern1 took 128.3 s of items in that report. The
bundle check gives the test's new time. Tests: `cli.import_f3d_last_item`,
`cli.import_f3d_last_item_refused`, `f3d.sweep_carried`.

Since mitcad#4993 (port patch 4993) the test checks #143 too, which is
parametric again (1.28 s in bundle-dev-963's report). It is the report's
last item, so the test replays the whole timeline again
([f3d-rounds-4.md](f3d-rounds-4.md), the section of mitcad#4993).

## A result evaluated ahead, judged by its faces in the document (mitcad#4965)

`cli.f3d_edit_reported`'s Fillet1 (a rounding of some 40 edges of the
reported design's last body) is the item its test's import spends most
of its time on. Its trace in a check slot (one run alone on dev, the
import's clock, the wall clock in brackets):

| Step | Time |
|---|---|
| Definition 1, the file's edges (read), on a worker | 18.3–19.7 s (24.5–35.7 s) |
| Definitions 2, 3, 5 and 8 (other edge sets) | 0.25–0.6 s each |
| Definitions 4 and 6 (more edges, on workers side by side) | gave way at their share, 20 s |
| Definition 1 again, from the document's cache, its faces checked | 1.0 s |
| Fillet1 in all, of its item's 60 s | 39.7–41.2 s (59.9–75.8 s) |

The whole import took 110 s of the wall clock (Fillet1 76 s, a loft 16 s,
an extrusion 3 s, a chamfer 2 s, the other items under 0.2 s each, the
final bodies' comparison 12 s); the rest of the
test's 210–290 s in the checks is the edits' recomputes, which build
Fillet1 again with each edit. Since this change the test prints both
times, the items of 1 s or more on the import's clock and their slow
definitions, features and fillet tries (`slow-steps.cmake`), so each
bundle check's log says where its time went and which try of the
rounding takes it.

Definition 1 came within 9.9e-5 of its state, its change the file's to
0.0000 mm³: a loose match the item made itself, so its faces are asked
(`geometric::faces_asked`, mitcad#4830). Its result was still on the
worker that evaluated it, and the faces are measured on the document's
bodies: its side had "0 new faces", and the file's 137 new faces were
measured against the bodies before it. In bundle-dev-895 that refused it
(one of the file's faces of 62.8 mm² 0.41 mm off: "its faces are not the
file's beyond 0.01 mm"), and with the other definitions cut short by the
item's time Fillet1 fell back. Since the faces on bodies the other side's
item left alone are not judged there (`geometric::settled`), nothing was
judged: no verdict, so no loose result evaluated ahead could count as
lying on its state (`settled_by_faces`, mitcad#4841), and every such
rounding or chamfer looked on for a closer definition. Now a result
evaluated ahead is taken into the document before its faces are asked
(`taken_in_before_its_check` in `lib.rs`, as one beyond
`history::UNSETTLED` already was; the same rule as `faces_asked_ahead`
of mitcad#4959 below, found on another design at the same time, which it
now calls). Taking it in reuses the worker's
results from the document's cache. Fillet1's own faces then agree with
the file's but at its corners (10 of its new faces, 0.3 % of their
area, up to 0.139 mm off), so it still looks for a closer definition, as
a rounding with corners off does (mitcad#4841), and is taken in the end
as before. Test:
`geometric::tests::a_result_evaluated_ahead_is_in_the_document_before_its_faces_are_asked`.

In the bundle checks since mitcad#4880 (bundle-dev-911 to 920, the
branches that carry it), both tests passed every time:
`cli.f3d_edit_reported` 6 of 6 (209.7–292.8 s), `cli.wavy_fillet_reported`
6 of 6 (24.0–76.0 s). The wave-shaped rounding's failure in
bundle-dev-913 came from a bundle cut before mitcad#4880: its second
definition gave way at 20.00 s and failed at 20.19 s, the note order
that mitcad#4880 fixed. The test's time rose from about 120 s (up to
bundle-dev-886, on the nodes) to 210–290 s from bundle-dev-890 on; the
checks before mitcad#4880 kept no trace of the test, so which item and
step grew is left to the slow-steps lines of the checks from now on.

## The items after a thread with whole faces (mitcad#4987)

`f3d.sweep_carried` (design db73863f, 145 items, modelled threads in two
of its components) took 188 s with about 500 s of processor time until
14.12.2026. From bundle-dev-907 on it takes 380-580 s with 1400-2700 s
of processor time and about 400 MiB more memory at its peak, at the same
load beside it. The check history ties the rise to one change: the
bundles that carried mitcad#4833 (a modelled thread of the `.f3d` import
with whole faces, one face per flank, root and crest over all the turns)
are the slow ones (bundle-dev-895 and 902 with its branch, every bundle
from 907 on with it in dev), and none of the bundles between them is.

The import's report of the test's runs names where the time goes: the
roundings at the threads. The rounding of a thread's chamfer cone down to
its root (item 143) takes 90 s and falls back to the stored body (its
first definition's fillet comes out with a face whose outline crosses
itself, the others run out of the item's time), and the roundings of the
component with three threads (items 87 and 88) take 19-81 s and 6-60 s,
item 88 falling back in one run. The design's notes in
`tools/cli/f3d-designs/db73863f.txt` have items 88 and 143 parametric
before.

The thread's pieces were kept a face a turn on purpose (mitcad#343): a
rounding along a thread joins them only for its walk and splits its
result again (`split_joined_pieces`, `geometry/src/dressup.cpp`), as the
booleans near a thread take far longer on faces of many turns (a boolean
keeps a projection grid of each face it touches, on each core, over the
whole face). Whole faces from the thread on put every operation after it
on faces of all the turns.

To measure both bodies with one build, `MITCAD_THREAD_WHOLE=0` leaves a
thread that asks for whole faces in its pieces
(`detail::ThreadOptions::whole`, `geometry/src/thread_options.hpp`); the
geometry is the same. The item times of the design with and without it
are the measurement this ticket's fix starts from.

## Results evaluated ahead are in the document when their faces are asked (mitcad#4959)

The check above found the faces of a rounding on its state only where its
result was in the document. A definition evaluated on a worker (ahead,
mitcad#95) went into the document before its change check only when its
change was off the file's by volume beyond `UNSETTLED`. A loose match
within that by volume, which has its faces asked as well (mitcad#4830),
was measured on the bodies before it: the trace said "its new faces: 0
faces", the verdict was none, `on_state` stayed false, and the import
looked for a closer definition.

On one design of the corpus a rounding of a cross rib (four chains of
half the arm's width, its corners closed by vertex blends) matched with
its first definition in 0.22 s, 1.9e-5 off its state and its faces on it
within 0.006 mm. The search then started the second definition (the
arm's chains one after another). That definition's fillets failed one
after another and it gave way at its share and went on on its worker.
The import waited 60 s for it and then took the first definition. The
design took 75 to 120 s in the designs test, 60 s of it in this one item.

Now a result evaluated ahead goes into the document first wherever the
change check asks its faces (`faces_asked_ahead`: `geometric::faces_asked`
of its change and its loose distance), as one evaluated in the document
always was. The faces are then measured on the result, the first
definition is settled by its faces, and the trace says "no closer
definition looked for". Test:
`geometric::tests::a_result_evaluated_ahead_is_in_the_document_before_its_faces_are_asked`;
the design's row in `tools/cli/f3d-designs/` keeps its expectations
(every item parametric, the replay matching, the file's faces) with a
time limit of about ten times its new time.

## A rounding at a thread's end on the whole thread faces (mitcad#4969)

`f3d.sweep_carried` (`db73863f`) took three to five times its CPU in
the bundle checks after mitcad#4833, which gives modelled threads whole
faces (`whole_faces`). The design was imported twice on one node, once as
on dev and once with the threads' faces left a piece a turn (a probe
switch that was not committed), each with `MITCAD_IMPORT_TRACE` and
`MITCAD_DRESSUP_TRACE`, a debug build, `--no-compare`:

| | faces whole | a piece a turn |
|---|---|---|
| wall clock | 545 s | 267 s |
| CPU (user + system) | 1957 s | 497 s |
| the items' seconds | 216.0 | 129.3 |
| parametric / fallback / skipped | 135 / 2 / 8 | 136 / 1 / 8 |
| item 143 (Fillet6) | 90.6 s, fallback | 1.5 s, parametric |

Only one item's time grew: item 143, the rounding of radius 0.5 round
the thread's chamfer cone (five edges: the cone with the flank twice,
with the crest and with the crest's roundings on either side). The
thread items themselves are no slower (0.5 to 2 s each). The other
items' times differ by up to 6 s either way between the two runs (items
27, 87 and 130 are faster in one run, slower in the other). The item
explains the CPU: its four definitions are evaluated side by side, each
ran its ways past the narrow faces (four tries of 1.7 to 26 s each that
find nothing to fill) until its share of the item's time was over, and
the try on the file's exact state ran them again.

Where it departs: the geometry kernel's fillet, as given, fails on the
first try (0.7 to 1.5 s) with "the outline of a face of the result
crosses itself" (`BRepCheck_SelfIntersectingWire`) on a face whose box
is centred on the thread's axis at the middle of the thread: one of the
thread's whole faces. On the pieces the same five edges, found by the
same names (the long edge with the flank is two edges there, across the
pieces' boundary), are rounded at once. With the faces whole, the flank
is one face on both sides of the chain: the rounding runs along it and,
at its ends, past the narrow cone onto the same face again a turn
further on. On the pieces these are different faces. The body before
the item has the file's 46 faces and is within 4.4e-3 mm of the file's
state. The kernel's own failure on that body has not been traced yet:
it needs that body, dumped (`MITCAD_IMPORT_DUMP` with
`MITCAD_IMPORT_TRACE`), and the fillet run on it and on the file's own
state in the OCCT lab against port patch 0910 (the OnSame end at the
root of this same item, mitcad#343). That work goes on in mitcad#4969.

## Not on its state with a widened edge (mitcad#4837)

The faces check samples the new faces. It does not see an edge that the
geometry kernel left off its faces and widened to cover the gap: the faces
on each side of that edge lie on the file's, but the body between them
does not. A lid's last rounding (1.5 along four straight edges of the top
rim) ended wrongly on the replay's body where one edge meets the rim's
earlier rounding of 0.5. The end left an edge of 1.67 mm tolerance there,
and the final volume came out 5.3e-5 below the file's, with a deviation of
0.0136 mm. Each of its 25 new faces lay within 0.01 mm of the file's, so
the change check found it on its state and the first definition was taken
without looking further. The widened edge's tolerance also gave the
changed faces 12 mm³ of slack, so their volume did not tell either.

The geometry kernel's changed volume now also gives the widest edge of the
faces the change added (`Kernel::changed_volume_and_widest_edge`). A
result with an edge wider than the geometric tolerance is not on its state
(`geometric::closes_within`), for dressups (`Taken::on_state`) and for
extrusions (`faces_on_state`) alike, and the trace says so. The import then
looks for a closer definition as before mitcad#4841. A kernel that does not
give the widest edge holds nothing against the result. Test:
`geometric::tests::faces_close_only_without_a_widened_edge`.

What makes the end go wrong: on the file's own body before the item, the
geometry kernel's rounding builds the file's result (OCCT lab, dev's port
chain: 169 faces, the volume within 3.4e-10, every edge within 1e-4 mm).
On the replay's body it leaves the widened edge, whatever order the edges
are given in, with or without the contour stops at turns, and at any of
the body's tolerances from 1e-7 to 1e-4. One edge of the four alone is
enough. At that end, the two bodies' vertices agree to 1e-15 mm and their
edges and curve types are the same. The rim rounding's cylinder differs
only in its frame: the replay's (the kernel's own frame for a rounding
between two planes) has its seam on the face's contact with the top, the
file's is turned 45 degrees. A synthetic pocket with either frame builds
right, so the frame alone does not explain it. The OCCT lab cases
`4837-lid-end-rounding` and `4837-lid-replay-end-rounding` hold both
bodies.

## The checker on whole thread faces, and the final bodies of a board (0.90.0, mitcad#4837)

Three parts of `f3d.corpus_designs` ran past their timeouts in 0.90.0's
release check. Each design of those parts was imported with 0.89.0's and
0.90.0-rc2's packaged command line, one after the other on the same
machine. Most took as long as before, or less. These were slower:

| design | 0.89.0 | 0.90.0-rc2 | where |
|---|---|---|---|
| a box of twelve modelled threads | 69 s | 106 s | each thread 1-2 s → 3.5-9 s; the rounding after them 17 → 42 s |
| a frame whose suppressed rounding has a tangency weight | 31 s | 101 s | that rounding fails (mitcad#4862's weighted conic) and is retried for 60 s |
| a drum of patterned tapped holes | 30 s of replay | 138 s of replay | a pattern's copies 0.17-0.40 mm off, tried by all 18 definitions (86 s; see mitcad#5075 below) |
| a board of a hundred small parts | 34 s | 50 s | its final bodies of the file's measures measured, 14 s |

**The whole thread faces.** A sampling profile (gdb, the release build)
of the box shows where the time went: in OCCT's checker
(`BRepCheck_Analyzer`), in the test whether a face's outline crosses
itself (`BRepCheck_Wire::SelfIntersect`). On a thread's face over all
its turns that test intersects the face's long curves with each other.
Only 4 of the 126 samples of the roundings were in the kernel's fillet,
and 73 were in that checker. The checker ran on the whole faces again
and again:

- in the thread, once as `detail::join_surface_pieces` joined them and
  once more in the thread's final check. The join works on a copy of
  the body, so none of its faces were the body's any more, and the final
  check took the whole body. The thread now checks its pieces, a turn
  each, before they are joined. The join checks the faces it joins. After
  the join only the shell's closure is checked
  (`detail::require_closed_near`): 0.02 s instead of 2-4 s a thread;
- in each rounding after the threads, which checked its whole result
  (`name_result`). Where the body was found valid, a rounding now checks
  only the faces it changed, as a boolean does
  (`detail::is_valid_where_changed`). A thread's result is marked as
  found valid where its body was, as a local boolean's is. So the
  booleans and roundings after a thread no longer check the faces it
  left alone.

**The board's final bodies.** Since mitcad#4936, a final body of the
file's measures is measured by its points too, for at most 2 s. A board
of 107 such bodies spent 14 s on them in a release build and 29 s in a
debug one. Now they are measured for 10 s in all; the rest stay
unmeasured. The rows that ask for every stored body measured
(`surface deviation:`) have at most four bodies.

**Not fixed here.** The weighted conic of a suppressed rounding that
fails (mitcad#5074), and the pattern whose copies the face check now
refuses (mitcad#5075).

## A pattern whose copies the file turns otherwise (mitcad#5075)

A drum's rectangular pattern of a counterbored hole, its drill dent and
the circular pattern of the two (8 elements over 26.25°) took 1.7 s in
0.89.0 and fell back after 86 to 152 s in 0.90.0-rc2. The cause is in
the file: its copies of the circular pattern's elements turn 26.30° over
the eight (3.7571° apart), its original row 26.25° (3.75°), as if the
copies took the angle rounded to 0.1°. The original hole, the circular
pattern and the copies of element 0 lie on the file's faces; element j
of every copy lies 0.058 × j mm off them (0.17, 0.29 and 0.40 mm at
elements 3, 5 and 7). No MitCad pattern copies one element otherwise
than the original: the same definition on the file's own state before
the item puts element 3's copies 0.171 mm off. 0.89.0 took the result
by its volume (the change 0.0000 mm³ off); since mitcad#4830 its faces
refuse it, as they should.

The time went after that refusal. The try from the item's own start (the
state before the copies', each copy an operation of its own) gave up
after 7 s, all 18 definitions tried. The item was then tried from the
state right before its last operation, which holds every copy but the
last: each definition made all its copies again over the file's ones,
a body of 323 faces, 14 to 53 s each, 140 s in all, and the item fell
back as before.

Now a result that changed the bodies as the file's operations did
together, by volume, and was refused by its faces alone shows those
operations to be the item's own (`own_operations_shown`, set by the
change check, `faces_refused`). Such an item is not tried from the
state right before its last operation: it goes on from its own start,
as an item whose inputs are not decoded does (mitcad#658), to the retry
on the exact state where its bodies carried an approximation, then to
its recorded deviation and its fallback. A try cut short by its time or
stopped shows nothing, and the item goes on as before. The face check is
as it was.

The pattern still falls back: its copies are not the file's. Whether
the import should repeat the rounded angle is the owner's call
(mitcad#5079).

## A chamfer's error builds the other corner types only where they differ (mitcad#4875)

The chamfer above (mitcad#4841) spent its 0.89 time in three rounds of
about 9 s: the chamfer at its size, past the narrow faces and on the end
planes, then the same whole chamfer twice more, with the other two corner
types, only for the error's words (`the corner type … builds it`). Its
try past the narrow faces with each edge at a corner apart had left the
body open, which sets the "why at a corner" text, and that text starts
the corner-type tries.

A corner type shapes only a vertex where bevelled edges of two contours
or more meet, three edges or more in all (`corner_vertices`); `bevel()`
is the only step that reads it. So each bevel now notes whether it met
such a vertex (`t_corner_shaped`, whatever the corner type), and where no
bevel of the failing chamfer did, the other corner types would retrace
the same steps to the same failure: they are no longer built, and such a
chamfer fails in one round. Two more cases build none: an error that
gives way to the selection without its tangent chains
(`with_own_chains`' first build, `t_error_gives_way`; there the words
were built twice, once for an error nobody reads), and one that gives way
to the bevel folded out of the body. Where a bevel meets such a vertex
(the three bevelled edges of `geometry.chamfer_narrow_face`'s `corner
types`), the two extra rounds still run: they buy `the corner type chamfer
or miter builds it`. The trace says which: `for the words, the other
corner types: not built, …`, or each one built with its seconds.

Which change lets the at-corner try reach the bevel (by the code; the
0.86 and 0.89 releases have no per-try trace): the at-corner try in 0.86
filled nothing or built nothing, without an error. The spaces past the
rims a chain ends on where a face ends in a point, and the second try
with those spaces only as long as their end faces leave the contact lines
(`fill_overflow`'s pointed ends and short ends, first in 0.87, mitcad#4124),
give the at-corner try material to fill that 0.86 did not have. The
regions tried against the body near them (mitcad#4396, 0.89) test the
same spaces against a part of the body, which changes what is filled only
where a boolean with the whole body failed and one with the part does not.
`MITCAD_DRESSUP_TRACE` on that definition with today's kernel says which
try it is: a `short ends` try in its line points to the first.

## The drum's pattern between checks (mitcad#5101)

The drum's pattern above (mitcad#5075) fell back after 68 s in two
bundle checks and came in parametric in two others, and it took 107 s of
the wall clock in a later one. With `MITCAD_IMPORT_TRACE_DIFF` (the
faces a result and the file's state differ in, also where the volumes
take the result) the cause is the same in every check. The state before
the item is exact. Its read definition evaluates at once, and its new
faces lie 0.173 and 0.289 mm off the file's, at the copies' elements 3
and 5. The copies are placed at the file's angle of 26.30°, not at the
inner pattern's 26.25°. The face check (mitcad#4830) refuses that, and
no time share decides it: the item falls back in every check whose
branches hold mitcad#4959. The 68 to 107 s were its definitions, each made again
from the state right before its last operation, 24 to 35 s each.
mitcad#5075 no longer tries that route for such an item, so it falls
back in about 7 s.

The item can become parametric only by the rule of mitcad#5079 (the
inner angle rounded to 0.1° for the copies), which needs the owner's
decision. A design row may not allow a fallback (the lab queue in
`docs/development.md`), so the design stays out of `f3d.corpus_designs`
until #51 is parametric and its patterns #20 and #32 are back within its
check time (mitcad#5000).

## Tries past the narrow faces that cannot find anything, a probe's steps, a failed group (mitcad#4855)

Three CLI tests of a chamfer's import and of two reported designs keep
each step's time in `steps.log` (`tools/cli/slow-steps.cmake`). Their logs
in the bundle checks named the steps that took the time:

- **Tries past the narrow faces.** In one imported design, 116 searches
  past the narrow faces ran, and 110 of them found nothing to fill (187 s).
  A rounding of the nut design spent 37 s of its 47 s in four such
  searches, all empty. The tries run with and without walls, each edge
  at a corner apart or not. The try with walls looks for the same spaces
  past the far edges as the try without walls, plus the walls rising
  past them. So it took the earlier try's search again and its own.
  `fill_overflow` now reports what it found (`OverflowFound`): whether a
  face counted (narrow, or ending on a rim a chain ends on), whether one
  counted as narrow, whether the spaces past the far edges gave anything,
  and whether any region was found at all. `over_narrow_faces` uses this
  in three ways:
  - Where no face counted for one grouping (each edge at a corner apart
    or not), it leaves out that grouping's other tries.
  - Where a try without walls found no space past the far edges, the try
    with walls (the same otherwise) looks for walls only
    (`past_known_empty`).
  - Where no face counted as narrow either, it leaves that try out too:
    walls are looked for past narrow faces only.

  Each of these is the result the try would have had. The trace says why
  a try found nothing: `nothing to fill (no face beside the edges counts
  as narrow)`, `(no space past the far edges, no wall)`, or `(the body
  filled is not one valid solid with the edges whole)`. A try left out
  says `left out: …`. The searches that remain are the next step where
  the logs still show them.
- **A group of a pattern's rounding built alone.** Groups of one kind are
  first tried one of each kind alone at the exact size (mitcad#3375), only
  to tell whether they build so. One such try took 22 s, 2 s of it in the
  kernel's roundings, before all the groups were built together with the
  same steps. That probe now leaves out two steps that never fail and
  only reshape the built rounding, which the probe throws away: ending it
  where it ran past a chain's end (`ended_where_run_past`), and carrying
  it on past an end (`carried_on_past_ends`). Whether the probe builds is
  the same as before. Its result is never used. `MITCAD_DRESSUP_TRIES`
  times both steps and the rolled-past check (`rounding rolled past a
  narrow face`, `rounding ended where it ran past a chain's end`,
  `rounding carried on past a chain's end`) wherever they run.
- **A group that failed with all the groups together.** Where all the
  groups at their exact size fail, and the error names the edges of one
  group, that group fails alone at its exact size too: the kernel rounds
  the groups apart. This is the same reasoning the probe uses. The group
  is now built first, on the input, its try at its exact size not made
  again, as after a failed probe. Built after the others, it was tried at
  its exact size once more on their body: 10 s of a rounding's 27 s. The
  kernel took 5 s over the group's other contour before failing at the
  named one, and did so twice, in the sets' order and in the body's. The
  kernel computes every contour even after one has failed, which is why
  the failing try costs as much as the contours that build.

Whether these bring the three tests back to their earlier times shows in
the next bundle check's `steps.log`. The tests' expectations are unchanged.

## The reported nut design's roundings: end planes, the filled body's check (mitcad#4855)

After the changes above, `cli.f3d_stored_profile_face` and
`cli.chamfer_end_wall_reported` came back to their earlier times.
`cli.chamfer_remnants_reported` still took 109 to 131 s on a node, where
62 to 80 s is the target. Its `steps.log` in bundle-dev-971 gave 106 s
for all the features. Most of the extra time was in two kinds of step,
and both ended with nothing:

- **Ending a rounding where it ran past a chain's end.** Five roundings
  spent 17.8 s in `ended_where_run_past`, and every one of them kept the
  kernel's rounding. A rounding of 14 pieces of a thread's crest took 4.9
  s there, with no build inside. One of three edges took 8.1 s, with
  three failed builds.
- **Tries past the narrow faces.** A rounding beside a thread's crest
  spent 16.2 s of its 21.6 s in four searches past the narrow faces, and
  all of them found nothing. The two tries with walls (5.2 and 6.7 s)
  found walls, filled them and dropped the body filled. The rounding was
  then built another way in 0.4 s.

Three changes give the same results with less work:

- `end_planes`, in the exact form `ended_where_run_past` uses, measured
  the distance from each end's box to every other picked edge. On a
  thread's crest those are its turns, most of them far from the end. Now
  each picked edge's box, taken from its curve, is made once per search.
  The distance is measured only to edges whose boxes come within twice
  the tolerance of the end's box. An edge whose box lies farther away
  lies farther away itself.
- `ended_where_run_past` looked for the ends twice: once to tell whether
  the rounding ran past one, and again for the first extent (1.5 reaches)
  when it ends the rounding on them. The second search is the same, as
  the rounding's own form matters only outside the exact form. The ends
  found the first time are now used again (`ended_on_end_planes`'s
  `at_first`).
- `fill_overflow` checked the filled body as a whole (`BRepCheck_Analyzer`)
  before it looked whether a selected edge had been split or lost in it.
  Either way it returns nothing. On a body with a thread's faces, that
  check takes seconds. The cheap look at the booleans' history now comes
  first. The trace tells the two cases apart: `nothing to fill (a selected
  edge is split in the body filled)` or `(the body filled is not one
  valid solid)`.

The steps inside these are now timed too. `mark_try` adds a step's end,
with its time, to the line of the try being timed. `ended_where_run_past`
marks how many end planes it found, whether the rounding ran past one,
and each extent of ending on them. The fillet's search past the narrow
faces is a try of its own (`past the narrow faces`), and its line marks
each of its ways: the narrow face found, rolled over, rings, groove ends,
tangent and rising far edges, over the narrow faces, and the end planes.
The groups of edges apart, the rings and the build over the cut-outs are
tries of their own as well. The outermost fillet's line marks where its
walked faces were put on their surfaces. The slow tries of 1 s or more
are printed in the test's output, with their marks. The next bundle
check's log names the step that still takes the time, if one does.

## A short edge beside a rounding's selection: tight tolerances again (mitcad#4855)

With the changes above, `cli.f3d_stored_profile_face` took 61-97 s on the
nodes in bundle-dev-977 to -996 (mostly 68-81 s) and
`cli.chamfer_end_wall_reported` 88-127 s. Both are at their targets.
`cli.chamfer_remnants_reported` still took 92-111 s, where 62 to 80 s is
the target. In bundle-dev-996 its features took 94.5 s of its 98.5 s.
Most of that time was in three roundings of the nut design beside its
threads:

| Feature | Time | Where it went |
|---|---|---|
| F150 Fillet5 | 18.5 s | Failed at the defaults in 0.3 s (no start for the rounding along an edge on the thread's crest). Four searches past the narrow faces then took 14.5 s and found nothing: no space past the far edges (1.2 s and 2.7 s), and walls whose filled body is not one valid solid (4.8 s and 5.2 s). The rounding was built over the cut-outs in 2.7 s. |
| F142 Fillet5 | 8.4 s | The kernel's build of 3 edges failed at the defaults twice, in the body's order and the sets' order (3.1 s and 3.0 s). It was then built in parts. |
| F92 Fillet5 | 8.1 s | The rounding ran past an end plane. Ending it on the end planes failed at each of the three extents (2.1 s each). |

The test took 62 to 80 s while mitcad#4371's first form was on dev
(bundle-dev-678 to -812). That form built a rounding again at tighter
tolerances where an edge of its selection, or an edge meeting one at a
vertex, is shorter than 0.001. It was reverted for an imported design
whose tangent chain took on a piece 0.000001 long, its two ends within
their vertex tolerances (mitcad#4432). mitcad#4507 brought it back only
for a short edge of the fillet's own selection, never one that is one
point to the kernel. That left out the short edges beside the
selection. No tight try runs in the test's log of bundle-dev-996. That
the nut's roundings beside a thread's pieces meet such an edge is what
the next check is to show, not yet seen.

Short edges beside the selection are back now, still without what broke the imported design. The
outermost fillet decides once, on its selection as given, whether an
edge it does not select meets one of its edges at a vertex and is
shorter than 0.001 without being one point (`short_edge_beside`,
`t_short_beside`). Only then does a failed try at the defaults take the
tight tolerances (`kTight`), on the input and with the edge pieces
merged, before the faces of one surface are joined and the narrow strips
collapsed. The piece mitcad#4432's tangent chain took on is one point and
still left out. A tight try for such an edge is timed as `fillet's way:
tight, a short edge beside`. `slow-steps.cmake` counts these tries and
those that built in each test's output, quick ones too. The next bundle
check's `steps.log` shows which roundings now build at the tight
tolerances, and how long the three tests take. Their expectations are
unchanged.

## Fillet1's definition 1, try by try (mitcad#4965, second round)

The slow-steps lines `cli.f3d_edit_reported` prints since its first
round, read from one check slot's run of bundle-dev-966 (node-135, the
test 170 s), name the step. Fillet1 rounds 62 edges of the reported
design's last body. Its foot corners (`FootCorners`, mitcad#1987) split
them into passes, and one of the passes is a single build of OCCT's
fillet that takes nearly all of the definition's time:

| Fillet1 evaluated | The whole fillet | Its passes (the kernel's own time) |
|---|---|---|
| import, definition 1 (on a worker) | 20.8 s | 47 edges failed twice (0.55 s, 0.45 s), **48 edges built 16.9 s**, 4 edges 0.05 s, 12 edges 0.18 s; faces joined 0.04 s |
| edit 1 | 18.3 s | 47 edges failed twice (0.6 s), **48 edges built 15.2 s**, 4 and 12 edges 0.2 s |
| edit 2 | 19.5 s | the same, **48 edges built 16.3 s** |
| edit 3 | 21.5 s | 41 and 47 edges failed (2.9 s), **56 edges built 17.1 s**, 6 edges 0.3 s |
| edit 4 | 21.9 s | the same, **56 edges built 17.5 s** |

That one build, `BRepFilletAPI_MakeFillet::Build` on the body, is
15.2-17.5 s of each 18-22 s. Nothing in MitCad's own steps around it
takes more than a second, and no build of that length is made and thrown
away. Of the test's 170 s, the import took 83 s of the wall clock
(Fillet1 46.9 s, of which definition 1 20.9 s and the search for a
closer definition 20 s more, as its corners are 0.139 mm off, mitcad#4841;
the final bodies' comparison 20.5 s, 17.9 s of it the last body's
deviation) and the edits 87 s, 81.2 s of it Fillet1's four recomputes.
The five long builds of the kernel's alone are 83 s, half the test.

Where inside OCCT's build the time goes (which contour's walk, over
which of the body's B-spline faces) is not in the traces. The rounding's
input written for DRAW (`MITCAD_DRESSUP_DUMP` with
`MITCAD_DRESSUP_DUMP_ONLY=F35`, mitcad#4993) and the 48-edge pass run
under a profiler in the OCCT lab would name it. That is a port patch's
work and is left for the owner to decide.

A second cost showed under load. `BRepFilletAPI_MakeFillet::Build` took
a progress range but did not use it (`ChFi3d_Builder::Compute` asked no
user break), so a definition that gave way at its share went on to the
end of its kernel build. Once the item was taken, the replay could stop
it only between builds. In this run the last build of one of the two
definitions that gave way (51 edges, failing after 18.8 s) ran some 16 s
after Fillet1 was taken, beside the final bodies' comparison. On a loaded
machine such a build holds a processor the next items and the comparison
wait for.

Since mitcad#5210 (port patch 5210,
[its note](../../../third_party/vcpkg-ports/docs/fillet-build-stopped-by-a-cancel-5210.md))
the fillet build asks its range for a user break before every section of
its walks and between its stripes, its corners and its reconstruction,
and MitCad's fillet builds all run in the cancel request's range
(`detail::build`), so a definition that gave way stops inside its kernel
build when its share or the item's time is up. In the OCCT lab a build of
24 walked stripes (some 4 s) asked about 24,000 times, and a break asked
for 1 s in was answered within 0.1 s. Two stretches still ask nothing: a
corner's surface intersections (up to about 1 s each on the lab's wavy
case) and the reconstruction of the result at the build's end (about a
third of that build); a break there is answered when they end. The trace
of `cli.f3d_edit_reported` in the next bundle check shows whether a
definition that gave way still builds after Fillet1 is taken.

Port patch 5237 made those two stretches ask (mitcad#5237). In
bundle-dev-1007's trace one of the two definitions that gave way still
came back 1.1 s after Fillet1 was taken (the other at once): its 51-edge
rounding in the body's order, the retry after the listed order's build
failed at two corners, came back from the kernel 1.1 s after the cancel
(the kernel's build itself was cut short: its try has no mark, as
`detail::build` threw `Cancelled` when it returned). Comparing the two
definitions' times puts that stretch inside the build, not after it. In
the OCCT lab two more stretches that asked nothing were found and made to
ask (port patch 5376, mitcad#5376): the rounding over slot mouths tried
after a build fails at slot mouths (port patch 1210; it ran outside the
build's scope), and inside a build the joins of blends across notches
(a third of a second on a lip cut by eight slabs); approximations, corner
plates and normal projections ask too. Whether one of them was this
design's stretch the lab cannot show without its body. From that patch on,
`MITCAD_DRESSUP_TRIES` marks a kernel rounding stopped by a cancel with
when its build last asked unbroken, when it answered the break, where its
progress stood then and when it came back, so the next check's trace names
any stretch still long.

For the owner's decision on the item's time: Fillet1 takes 39.1 s of its
60 s on the import's clock (46.9 s of the wall clock) in this run, and
39.7-41.2 s in the runs of the first round. Of that, definition 1 is
17.8-19.7 s and the closer-definition search one share, 20 s. The
import's clock leaves out the time spent waiting for a processor
(mitcad#4880), so a full load beside the test should raise the wall
clock rather than these numbers. Whether it does is the measuring run
(the probe alone and beside a full CPU load), which is the orchestrator's
decision.

## Parts past their limits in the dev bundle checks of 15.12.2026 (mitcad#4837)

In bundle-dev-945 to -950, two to four of the eight `f3d.corpus_designs`
parts ran into their TIMEOUTs in each check. The parts' limits are not the
cause, and they stay as they are.

**What a limit counts.** A part's limit was then `ceil(1.25 *
max(longest, sum / 2)) + 60` s of its designs' check times
(`f3d_design_part_timeout`; half as much more since mitcad#5073),
because a part's children import two designs at once. "207 s of check
time (limit 190 s)" is therefore 104 s of designs two at once, plus a
quarter and the start. The part's first line now gives both numbers
("207 s of check time, 104 s two at once (limit 190 s)").

**What ran past it.** Each design's time is in the runner's records (the
profile's `files`). A design's line shows in the part's log only once
every design before it in the list has ended. Designs that did not slow
took 1.0 to 1.5 times their check times. These took 3 to 6 times theirs:

| design | check time | in the checks | where | ticket |
|---|---|---|---|---|
| 9c3751cd | 19 s (46 s since mitcad#5984, 31 s since mitcad#6082) | 70-176 s from bundle-dev-911 on (17-24 s to -908); 46-73 s in bundle-dev-1187 and -1190 | a suppressed rounding's weighted conic fails, and the narrow-face tries run twice; since mitcad#5777 the suppressed roundings #37 and #41 build (10-16 s and 16-24 s of the wall clock), the design's work then, recorded in its row; what the two did is in [the last section](#the-suppressed-roundings-of-a-node-of-tubes-mitcad6082) | mitcad#5074, mitcad#5984, mitcad#6082 |
| fc1b7b7e | 29 s | 119-183 s | the same rounding, in a document it opens | mitcad#5074 |
| 3282222f | 31 s | 157-180 s (59-72 s to bundle-dev-904) | #51 falls back after 105 s of the wall clock | mitcad#5075 |
| 49ccc315 | 36 s | 118 and 140 s in -943 and -947, 61-90 s otherwise | #35 falls back after 77-79 s in those two checks | mitcad#4868 |
| 11d7acd2 | none (counted as 30 s) | 83-123 s | #17 and #21 fall back; the row came with mitcad#5030 | mitcad#5030 |

A design now gets a line of its own when it takes more than twice its
check time ("slowed: 177 s, more than twice its check time of 31 s"). It
is not a failure, and the row's check time stays as it is.

**Where the parts ran.** A part runs on a cluster node when one has room
for its predicted memory. That prediction is its children's two largest
peaks, each times 1.25, plus its parent. Otherwise the part starts on the
machine of the runs, at once or after the 300 s of node-only time. In
bundle-dev-948 and -950, parts 7 and 8 ran there, with the system's CPU
load at 83 %, and timed out. Part 7 was predicted at 9.6 GiB, which no
node had (each node kept 9.1 to 9.4 GiB available). Its share came from
3282222f's peak, 5.1 GiB while #51 falls back, beside 57d68164's 2.7 GiB.
On that machine, designs that are sensitive to load took up to twice
their node times: c342bfa7 37-124 s, e3c34193 26-100 s, b832916a
60-182 s.

**The trace's body cuts (mitcad#4793).** The cuts stop at 4 s per body.
Each stop is told in words ("the cut was stopped after 4 s, the trace's
time for a body", "the bodies have 6736 faces, more than the 300 the
trace cuts"). The time from "comparing the final bodies" to the replay's
end was:

| design | before mitcad#4793 | now |
|---|---|---|
| b832916a | 136 s | 3-4 s |
| f43a378e | 107 s | 1-4 s |
| 5ef2dbd5 | 67 s | 19-31 s |
| 3282222f | 134 s | 20 s |

In the last two, the time goes to the deviation of one large body, not to
the cuts: 10.5 s for a body of 106 faces and 14.6 s for one of 229 faces.

## Part failures in the dev bundle checks of 16.12.2026 (mitcad#4837)

In bundle-dev-970 to -978, every check had at least one failed part. The
check times were measured again from bundle-dev-978 on (the 75th
percentile of each design's runs, docs/development.md). In bundle-dev-978
no part ran out of its time: the parts took 115 to 317 s. Each failure
and its cause:

| check | part | design | what failed | cause |
|---|---|---|---|---|
| 970 | 8 | 53790e1a | Extrude2 and Extrude18 inputs inferred | mitcad#5150; the row keeps them inferred until then (mitcad#5153) |
| 971 | 4, 7 | 916fb62a and its copy outside the folder | body #2 up to 0.0729 mm from the stored one, over the row's 0.07 mm | see below |
| 971 | 6 | 9c3751cd | still running at the deadline after 75 s (check time 19 s) | its suppressed rounding's weighted conic, mitcad#5074; out of the test since |
| 973 | 1 | fc4f1709 | 104 faces against the file's 105 | the plate one face short from #123 on, mitcad#5077; the row allows it since |
| 973 | 7 | the part | out of its time, five designs not started | the check times before the new measurement (f9d6d78a 28 s, now 46 s; 64c09d06 12 s, now 22 s) |
| 974 | 5 | 36f79fb9 | Fillet3 and Fillet16 fall back, 129 faces against 128 | not known yet: mitcad#5233 (also in -949, -952, -967) |
| 975 | 4 | 916fb62a | as in 971 | see below |
| 977 | 2 | 9e53857a | Extrude6 falls back, 49 faces against 45 | out of the test until mitcad#4024 |
| 977 | 5 | the part | out of its time, 12ba73d9 69 s (check time then 25 s) | the old check times, as in 973 (12ba73d9 now 37 s) |
| 977 | 7 | 49ccc315 | Fillet5 parametric only after a retry | mitcad#4868; out of the test since |
| 978 | 8 | 916fb62a | as in 971 | see below |

**916fb62a's 0.0729 mm.** The value is the same in every check
(0.072909864217229031 mm), measured on the file's side. It comes from the
four corner faces of the rounding #7, where its 1 mm radius runs over
#6's 0.5 mm roundings and the kernel builds another corner than the file
does (mitcad#4991). The row's 0.07 mm came from the replay's side
(0.067 mm). The row fails only in the checks whose body comparison
reaches the file side's worst point before its time runs out, so the
outcome follows the host's load (mitcad#4992). Both tickets are open.
This round does not raise the row: a wider limit would hide the corners.

The rows were raised to 0.08 mm later (mitcad#5355). The failure went on
in bundle-dev-980 to -1005 (980, 981, 987, 993, 996, 1002 and 1005, one
row or both), always with the same value, and the checks between them
passed. The traces of the slots show the same body in both cases: the same
volume, 31 faces on both sides, 1015 points on the replay's side and 907
on the file's. Only the number of points measured differs. A passing
reading measured about 120 points a side in 9 s and saw 0.035 mm on the
file's side and 0.056 mm on the replay's. A failing one measured 236 to
444 points in 15 to 21 s. Its time is the import's ten seconds at the
clock's pace, up to four times them (mitcad#4917). Each of these
readings reached a corner-face point of the file 0.0729 mm from the
replay's body. The rows' 0.07 mm was therefore below a distance the
comparison measures on the unchanged body, so they failed whenever the
reading got that far. At 0.08 mm the rows still fail when the corners or
any other face move further away. The corners are still mitcad#4991's,
and the rows are lowered when it is fixed.

**Part limits against the check time.** In bundle-dev-978, parts 4 to 8
printed "304 s of check time (limit 288 s)". The sum is above the limit
because the limit counts the designs two at once. Since this round the
first line gives both ("406 s of check time, 203 s two at once (limit
365 s)"), and so does the line of a part that runs out of its time. Four
rows of 16.12.2026 had no `check time:` and counted the default 30 s:
48ff426e, 818fa4e2 and c6cf5a22 (one end cap assembly) took 35 to 105 s
in those checks, and 240891d0 took 6 to 9 s. Each now has the median of
its runs (93, 63, 39 and 8 s).

**mitcad#4793's numbers.** A passing part's design lines are not kept in
the bundle log. Only the profile's last run per part is kept, and it
holds no split. The table above (15.12.2026) is therefore the last
measurement of the time after the replay. The failed parts' lines of
16.12. show the import's own times: b832916a 82 and 175 s in all (replay
80 and 170 s), 5ef2dbd5 129 and 168 s, f43a378e 20 s. 3282222f is out of
the test (its #51 until mitcad#5079, its patterns until mitcad#5000).


## The time after the replay, checked per design (mitcad#5256)

mitcad#4793 limited the trace's cuts of the final bodies, but a passing
part keeps no design lines, so the bundle checks could not show what the
four designs whose cuts had taken minutes spend after their replay now.
Their rows now say so themselves: `after the replay: 15` (b832916a,
f43a378e, 5ef2dbd5, and 3282222f once it is back in the test). The
designs test (`f3d_design_after_replay` in
`tools/cli/f3d-design-rows.cmake`) measures that time on the import's
trace, from the last "comparing the final bodies" to the trace's last time
stamp. A design over its row's figure (times the check's time scale) gets
a note in its part's output, and the note says where the time went:

- the comparisons' time and the slowest two bodies, each with the stored
  body, the replay's body, their face counts, the time of its points each
  way, and the rest (making its points, the volumes and the boolean
  differences);
- the rest of the time after the replay (matching the bodies, the file's
  splits and the trace's cuts), with the bodies the trace cut and each
  reason in words a cut gave for stopping or failing, with its count.

A cut whose side is "not known" without a reason in words fails a design
with the key. Every design's time line is now followed by a line with the
same summary, with or without the key ("f3d designs: <id>: 12.40 s after
the replay: comparing the final bodies ..."), so a failed part shows it
for each of its designs.

The time itself is not a gate. The first bundle check with one
(bundle-dev-993, time scale 3) failed 5ef2dbd5 at 56.46 s against
3 × 15 s, but nothing in the import had changed: the comparison of its
229-face plate took 41.47 s, of it 1.27 s for its points and 40.20 s for
the volumes and the boolean differences. Those booleans do not finish
within the body's 10 s on the import's clock (`BODY_COMPARE_SECONDS`), and
the kernel keeps that time on the wall clock, up to four times it under
load (`BODY_COMPARE_SLOWER`): 14.6 s on 15.12.2026, 41.5 s on a loaded
check. The trace's cuts after it (8 s on the import's clock,
`CUT_SECONDS`) stretch alike. A time gate on such deadlines tests the
machine's load, and a margin wide enough for four times the time would
check nothing, so a time over the figure is a note and the figures stay
at the target, 15 s. In that check f43a378e took 0.46 s after its replay;
b832916a's part passed, so its line was not kept.

5ef2dbd5 is over its target at its cause: the plate's boolean
differences with the stored body never finish within the comparison's
time, so the comparison always uses all of it. It is a ticket of its own,
mitcad#5280.


## A rounding that failed in the file, not evaluated; db73863f's time (mitcad#5288)

`f3d.corpus_designs.2` took 139–169 s until bundle-dev-989 and 303–387 s
since bundle-dev-990, when `db73863f` (an assembly of 145 items, six
components) began to import and was dealt into part 2 by its check time.
Its stored bodies build in a few seconds; the import of 16.12.2026 in
bundle-dev-997's check (its trace in the check slot, 304 s from start to
end) spent the time on these items and the final comparison:

| what | wall | where the time went |
|---|---|---|
| Fillet4 (#130) | 75.9 s | five definitions (14.3, 1.4, 2.9, 41.0 and 1.3 s) and the retry on the file's state exactly, for an item that failed in the file |
| C-Pattern1 of the nut (#138) | 58.2 s | the copies' rounding (feature F145, 8 edge groups): 38.6 s, of it 26.3 s in the kernel's failures at the exact size |
| comparing the final bodies | 38.2 s | the bodies' deviations 15.7 s, the trace's own cuts 8 s, the rest below |
| Fillet5 of the core (#87) | 19.2 s | the kernel's result left open three times (6.7 s) before all groups together built (17.2 s in all) |

**Fillet4 failed in the file.** Its operation in the file's history left
every body as it was: the file's own rounding failed there too, and the
design row lists #130 as skipped, a rounding that failed in the file
itself. Its definitions round edges of a body of 128 faces where an end
face meets the crest of its modelled thread (`high_thread` faces). On
definition 1 the kernel's rounding comes out invalid (a face's outline
crosses itself, 3.7 s), the ways past the narrow faces find nothing to
fill, and the definition fails in words: the rounding of the edge
between the end face and the crest face `#11` is wider than that face,
which it would take away, and cannot meet the next crest face (`#10`)
beyond it, the face beside the edge being a free-form surface (14.3 s in
all). Definition 4 spent 41 s, most of it in the ways past the narrow
faces (the body filled past them in 10.5 and 19.7 s, the rounding on it
failing each time "where more than three sharp edges meet"). None of this could have given
the item's state: no rounding or bevel leaves its body as it was, so
once a definition builds, its result is off the state, and once it fails
it gives nothing. Every definition was evaluated anyway, then all of
them again on the file's state exactly (the retry that follows any
rounding the kernel failed on), and the item was skipped as failed in
the file.

Now (`core/import-replay/src/failed_dressups.rs`) a fillet or chamfer whose
operation the history shows left every body as it was, or that names an
earlier item's operation (so the history holds none of its own,
mitcad#343), has its definitions translated (its edges found, as an item
with definitions) and not evaluated; no retry on the exact state follows,
and the item is skipped as failed in the file as before, with its
placeholder and, where a body of the replay differs from the state beyond
the tolerance, the base feature that brings it there (as before: Base1,
for the body of 128 faces 0.022 mm off its state). Evaluated as before: an item whose operations
before its own may be its own (`item_start`), an import without fallbacks,
the learning dump, and an item whose deviating result the user keeps
(`--accept-deviations`). On the trace above the item ends after its
translation (116.7 s of the import's 304 s) instead of at 189.2 s: about
70 s less, the design about 235 s. `dressup_failed_in_file_5288_tests`
checks that the kernel is asked for no rounding of such an item, and for
one otherwise.

**C-Pattern1's copies.** The pattern's second definition (the fin and its
rounding, Fillet5 #137) rounds the fin's edges at the four copies, eight
groups in two kinds. One group of the first kind, alone at its exact size
as the groups of one kind are probed (mitcad#3375), fails in the kernel
in 5.1 s ("the geometry kernel's computation of the rounding along an
edge fails", along the edge between the copy's end face of the fin's
extrusion and the nut's face beside it). The groups are then built one by
one: each of the other three groups of that kind fails at its exact size
again (7.1, 7.5 and 6.7 s) before it builds (1.4 to 2.7 s more), and the
four groups of the other kind build at once (0.7 to 1.5 s). The original
Fillet5 fails the same way at its exact size (5.7 s) and builds its group
alone (1.1 s). mitcad#3375's trace of the same rounding found the way that
builds such a group: the narrow faces continued fail, the 0.1 % smaller
retry builds, as the contact of the concave edge's rounding lies exactly
on the edge where the nut's cylinder ends. That retry is a size trick,
which this round does not optimise. The real fillet needs the kernel to
round that group at its exact size (a rounding that takes a face away
exactly); until then each copy costs the kernel's failure. Left to the
follow-up of this ticket, with `MITCAD_DRESSUP_TRIES` to confirm the way
each group takes.

**The final comparison.** 38.2 s from "comparing the final bodies" to
"the final bodies compared": the trace's own cuts of the differing
material 8 s (their limit for all bodies; the housing's two stopped after
4 s each, the next body's left out), so the comparison's share without
them is about 30 s. Of it, the bodies' comparisons 20.6 s: the housing's
(51 faces) 10.5 s, its deviations 4.2 and 5.2 s over about 1 200 samples
each way; the body of 128 faces 4.8 s; the plug's (35 faces against the
replay's 41) 3.9 s; the other two 1.5 s. The rest (about 9.6 s) is the
faces only in the replay or only in the file, listed per body, and the
nut of 445 faces, whose deviation is not measured.


## C-Pattern1 of the nut: the copies' foot groups fail at their exact size (mitcad#5289)

`db73863f`'s C-Pattern1 (item 138) copies a nut's fin and its rounding of
radius 2 (Fillet5, item 137) four times. In bundle-dev-997's check it took
58.2 s, 26.3 s of them in the geometry kernel's failures at the exact size
(mitcad#5288). This round traced the tries and tried the case without the
file.

**The tries, group by group.** The import of the 0.91.0 release, with
`MITCAD_DRESSUP_TRIES` (there the pattern's feature is F144 and a base
feature comes before the item; the release has no probe of one group of
each kind yet):

| Try (one copy's foot group, 2 edges) | Seconds |
|---|---|
| the group at its exact size, the body's order, its foot corners' pass: the kernel fails (one faulty contour) | 6.9 to 9.4 |
| the group at its exact size, the edges as listed: the kernel fails the same way | 7.8 to 8.7 more (15.6 to 17.2 in all) |
| the group 0.1 % smaller: built | 4.3 to 5.1 |

The single-edge passes for the foot corners fail at once (0.1 to 1.0 s).
So nearly all of the time goes to the contour's walk at the exact size,
which fails after 7 to 9 s, while the walk 0.1 % smaller builds in 4 to
5 s. Dev's probe of one group of each kind (mitcad#3375) tries each failing
group once, 5 to 7 s a copy.

**Not reproduced without the file.** A body built from primitives in the
OCCT lab (the nut's cylinder of radius 25 ending 2 mm below the fin's foot,
over a bottom chamfer or rounding of 1, and the fin of lab case
`3375-fin-convex-after-concave`) rounds both foot edges at their exact
size 2 in 0.8 to 0.9 s, valid. The failure was traced on the replay's own
body instead (below).

**The narrow test.** (Since mitcad#6053 the check script of the design's
row, on the whole import `f3d.corpus_designs` makes; it no longer writes the
rounding's inputs, which a row's `probe:` can.) `cli.f3d_pattern_fin_rounding`
(`tools/cli/f3d-pattern-fin-rounding-test.cmake`) imports the design up to
the item (`--last-item 138`, `--no-compare`) and checks that the item is
parametric and verified and that the pattern's rounding builds every group
at its exact size: no try the kernel fails at the exact size (the foot
corners' passes inside a group aside) and no try 0.1 % smaller. It keeps
the rounding's input bodies with their DRAW scripts
(`MITCAD_DRESSUP_DUMP`, features F143 to F146), the import's trace, tries
and times in its work folder, and prints those paths. While the kernel
fails, it fails with each failing try and its seconds, the group lines
and the item's time. The dumped body is the case for the port patch that
builds the group at its exact size, or fails it at once.

**Dev's tries (bundle-dev-1003's run of the narrow test).** The pattern is
F145; F144, the original fin's rounding, fails the same way and builds
0.1 % smaller. The first three foot groups at their exact size failed in
10.4, 12.0 and 11.4 s, each try 5.2 to 6.5 s with one faulty contour, and
built 0.1 % smaller in 2.5 to 3.4 s (groups one by one: 2.7, 15.4 and
15.4 s); the fourth was cancelled by the item's time after 7.8 s, so the
whole rounding was left after 51.9 s and the top groups (5 to 8, one edge
each) were not reached. Group 1's probe failed in 10.45 s. The item took
60.5 s.

**The cause.** Each foot is a lens 0.538 wide: a face of two edges, the
concave one against the nut's cylinder of 25 and the convex one against
the fin's cylinder of 5.185. Both are rounded with 2, more than the lens
is wide, which the lens's rounding of port patch 0821 (JoinLensPair) does
as one S-shaped section. It walks the convex rounding twice between the
fin's side and the pipe round the concave balls' centres: first along the
convex edge only to find its balls' centres, then along a guide through
those centres and on to the balls at the lens's ends. Near the ends the
convex balls fold back, and the first walk ran on the whole pipe, whose end
is found by sampling and lies as near as the fold. On the dumped input (in
the OCCT lab) the first walk at 1.9999 ended on the pipe's end at 5.41032
along the convex edge; at exactly 2 it met the fold first at 5.41050, crept
there (50 of its 94 points within 4e-5 of each other, in steps down to
1e-8), and its last point, on the pipe's end, lay back past the fold. The
surface through that line took 26198 poles with weights from -3.05 to
4.87, which Geom_BSplineSurface refuses ("Weights values too small"): the
lens failed in 2 to 3 s, at 2 only (1.9999, 2.0001 and 2.002 built valid,
as did 2 on one edge with 1.998 on the other). The nut's cylinder ending
below the foot plays no part. The import tries the group twice and each
copy apart, so the 2 to 3 s became 5 to 6.5 s a try and the four groups 26 s.

**The fix (port patch 5289).** The first walk runs on the pipe only between
its sections through the lens's ends: it stops short of them, as the second
walk's guide expects, and away from the fold. In the lab on the dumped
inputs, every group at exactly 2: each copy's group of three edges valid in
1.1 s, each foot pair in 0.9 s, the whole F145 input in one rounding valid
in 8.4 s (12 edges), and the original fin's foot pair (F144) valid in
0.8 s. The narrow test now passes when every group builds at its exact
size; the item's new time is read from the bundle check's trace.

| Group (C-Pattern1, item 138) | Achieved / target | Cause of the gap |
|---|---|---|
| each group's way confirmed with the tries | 4 / 8 (dev's run: three foot groups failed at their exact size and built 0.1 % smaller, the fourth failed and was cancelled) | the top groups were not reached in that run; in the lab each copy's top edge builds at 2 with its foot pair |
| the kernel's failing step found (edge, faces, step of the rounding) | 1 / 1 | the first convex walk of the lens's rounding (above) |
| the copies' foot groups built at their exact size | 4 / 4 in the OCCT lab on the dumped input | the import's run comes with the bundle check |
| the item parametric, the design's row unchanged | 1 / 1 | |

### Second round: the definition with the rounding cut short by the item's time

bundle-dev-1010 held port patch 5289. The narrow test and the design's row
passed, but the item was matched only by its definition of the fin alone
(31.5 s, face counts 41 and 445 against the state's 35 and 434): its
definition with the fin's rounding (the fin and Fillet5 patterned) was cut
short by the item's time after 24.3 s. The pattern's rounding there (F145,
12 edges in 8 groups of two kinds) went, from the test's steps.log:

| Step | Seconds |
|---|---|
| group 1 (a copy's foot pair, 2 edges) alone at its exact size: built | 1.27 |
| group 5 (a copy's top edge) alone at its exact size: built | 0.31 |
| all 12 edges together: the foot corners' pass of each copy, a first build of 10 edges in the sets' order and again in the body's: the kernel fails (failure 5, 4 faulty contours) | 3.3 to 4.0 a copy, 14 in all |
| all 12 edges together, the single build after the passes | cancelled by the item's time after about 4 |

So the "10-edge group" is no group of the pattern and the 12 edges did not
fail in the kernel: the 10 edges are the first build of a foot corners'
pass (FootCorners in `geometry/src/dressup.cpp`, mitcad#1987: a corner's
convex edges after the others), and the 12-edge rounding was still running
when the item's time ran out ("left by an exception" in 18.2 s, the
cancel). Each copy's fin foot is such a corner: the convex foot edge meets
the concave one at an acute angle. Its pass takes out the copy's convex
foot edge and top edge, so its first build holds the copy's concave foot
edge alone: rounded with 2 on its own, the lens 0.538 wide beside it is
narrower than the rounding, and the kernel fails it (in 0.06 s alone, as
group 1's own pass shows). With one contour failed, port patch 0821 does
not join the other copies' lens pairs either (it defers a lens only where
nothing else failed): hence 4 faulty contours, after the kernel has walked
the other contours, 1.7 s a build. As the copies are rounded apart, the
pass fails the same way at every copy, and the single build of the 12
edges (8 s in the lab) came only after 14 s of them.

**The fix.** Where a fillet's edges lie in groups the kernel rounds apart,
round_edges builds a foot corners' pass's first edges in the groups of
that corner's own edges first, alone (first_in_own_groups); where they
fail, the first build of all of them fails too, and the pass is left out
at the cost of that build (the copy's concave foot edge alone, 0.06 s in
each order). The pattern's rounding then goes from the probes to the single
build of the 12 edges at their exact size. No try is made at another size,
and no limit is loosened. The narrow test now also requires the item's
definition with the fin's rounding to be evaluated within its time.

**After it** (bundle-dev-1021's check, the narrow test's steps.log): each
copy's foot corners' pass now fails in 0.07 to 0.13 s (its 1 edge, in each
order) instead of 3.3 to 4.0 s, all 12 edges are built together at their
exact size in 13.2 s, and the definition with the fin's rounding is
evaluated in 19.0 s (22.2 s of the wall clock) within the item's time. The
item is parametric in 30.4 s (35.1 s of the wall clock; before: 58.2 s in
bundle-dev-997, 31.5 s in bundle-dev-1010, where the rounding was cut
short).

Its result is not the file's: from the replay's state before the item
(state 86) the volume it adds is 2.8 % off the file's (147.89 against
152.10 mm³), with one new face up to 0.355 mm off. The definition of the fin
alone is off the same way (2.4 %, its copy's end face of the fin 0.357 mm
off), and at that point the replay's bodies before the item and the
file's state before it lie at the same distance (0.04 and 0.08 mm), so the
difference is the copies' own, not the rounding's and not an earlier
item's. The item is then matched from the file's state just before its
own (state 93, the base feature before it) by the fin alone, as before
(face counts 41 and 445 against 35 and 434): it stays parametric, but the
copies' rounding of the file is not what is matched there.

## Whole thread faces measured by the bundle check (mitcad#5261)

mitcad#5000 left two questions, and both need a run with and without a
thread switch. No single runs are made, so the designs test now makes
that run itself: a row's `probe:` imports the design once more with the
given switches and prints both runs' times item by item
(docs/development.md, the designs test).

- 63715f45 has `probe: MITCAD_THREAD_JOIN_ARCS=1`. Its own run gives the
  rounded threads with the flanks joined and the arcs a face a turn. The
  probe gives them with the arcs joined too. Compare the threads'
  `whole=` and `check=` phases and the definitions evaluated ahead (the
  sizing offsets and the thread) of #4 and #9. They show where the 1.6 s
  and 1.1 s more of mitcad#4833 go: the join itself, the threads' checks
  of the joined faces, or the offsets after them.
- 3282222f is back in the test as a diagnosis, with
  `probe: MITCAD_THREAD_WHOLE=0`. Its own run has whole faces, and the
  probe has a face per turn. Compare the face copy's steps of #20 and #33
  (the changes found, the copies placed and found reaching the body,
  united and cut) and the threads remade at each copy of #32. They show
  which operation the whole faces slow down. #51's fallback
  (mitcad#5079) is a diagnosis line, not a failure.

What the earlier traces of the check slots already show (bundle-dev-989
and -990, before mitcad#5000's tracing): each of 63715f45's flank joins
takes 0.013 to 0.037 s, and each checks valid. The definitions of the
first thread (#4) take 1.3 to 1.7 s on the import's clock, and the second
thread's (#9) second and third 3.6 to 5.9 s. So the join of the flanks is
not where the time goes.

## 3282222f's comparison of one body after the replay (mitcad#5394)

In bundle-dev-1016, 3282222f spent 21.69 s after its replay, 17.12 s of
it comparing one final body with the stored one (F2.b0, 106 faces both).
The trace kept by the check slot shows where they went:

- **The points, not the booleans.** Each side's 600 points (1763 and
  1830 with every face's and edge's) were measured to a quarter (443 and
  459) in 3.08 s and 7.11 s of measuring, 7 and 15 ms a point; the
  body's comparison ends at its deadline (10 s on the import's clock, 17 s
  on the wall clock under the check's load, `body_compare_options`), and
  the booleans then return at once without a result. The bodies of the
  file's measures beside it measured 0.07 ms a point (2638 points of a
  195-face body in 0.18 s). It is not mitcad#5280's cause, whose plate
  measures its points in about a second and spends the rest in its
  booleans.
- **Why its points were slow.** The faces only one side has show it: the
  file stores the tapped holes of the shaft (24 bore walls and 12
  tapered walls in the replay, copies of two holes) with a bore radius of
  8.7376 mm where the replay makes 8.7375, 0.0001 mm apart, and their
  tapers as far apart: the 19 mm3 between the volumes. The comparison measured
  a point to 0.00001 mm: a point found that near a face of the other
  body is measured there, any other point tries every face and edge whose
  box holds it, the free-form faces of the modelled threads with their
  surface searches too. Every point of those bores and of their edges,
  most of the first points of each side (one on every face, then the
  edges' midpoints), took the whole search.
- **The fix.** The import's comparison of the final bodies measures a
  point found within a tenth of its geometric tolerance (0.001 mm at the
  default 0.01 mm) there (`CompareOptions::resolution`, passed to the
  geometry's `compare`): the bores' points are measured at their own wall,
  as the points of bodies of the file's measures are, and still read
  their 0.0001 mm. A point within it reads at most it, never less than its
  true distance, so no deviation over 0.001 mm is hidden; the least
  surface deviation a design's row gives is 0.01 mm. No limit is raised
  and the booleans are not skipped: with every point measured within
  0.01 mm they are left out as before (mitcad#69). Tests:
  `body_compare_tests` (the resolution of the import's options) and the
  geometry's `test_compare_resolution_of_a_rounded_bore` (a bore 0.0001 mm
  wider, every point measured, the largest distance 0.0001 mm).
- **Its cut's words.** The trace's cuts of F2.b0 read "the cut was
  stopped: the import was stopped or memory got tight" on both sides. The
  import was not stopped, the watchdog did not give it up and the memory
  was never low (the trace's readings stayed at 1.1 GiB of 4.0 GiB until
  the comparison), so of the cuts' stops only the memory share at which
  the work done ahead stops (60 % of the limit; `Progress::ahead_monitor`)
  can have stopped them: the cut of the two nearly coincident bodies grew
  past it (a cut of this body ran out of memory before mitcad#4793), and
  that stop is cancelled without words. Its own time (4 s) would have
  said "the cut was stopped after 4 s". Each stop now says itself
  (`refs::CutStop`): "the import was stopped", "the watchdog gave the
  import up", "the import ran low on memory (... when last measured)",
  or "the memory in use reached 60 % of the import's limit, where the
  work done ahead stops too (... when last measured)". Test:
  `refs::trace_cut_tests::large_bodies_and_stopped_imports_are_not_cut`
  (the stop, not its words).

The bundle check reads its new time after the replay
(`after the replay: 15` in its row).

## The probes' first output read (mitcad#5395)

The probes of mitcad#5261 ran in bundle-dev-1016, under the check's load.
Their kept files (`<id>.trace`, `<id>.probe.trace`, `.txt`) answer both
questions. No run was made for this.

**63715f45, the rounded threads' arcs joined.** The arcs' join is not
slow. It joins 47 pieces into 7 faces in 0.04 s a thread, and the thread's
checks after it take 0.0005 s. The problem is the match with the file's
history:

| Thread #4, definition | volume / area, a face a turn | the same, arcs joined | centre of mass, a face a turn | the same, arcs joined |
|---|---|---|---|---|
| 1 (the thread alone) | 14538.931 / 9152.126 | 14538.931 / 9152.126 | 0.02, -0.74, -0.01 | -0.03, -0.74, -0.14 |
| 2 (two offsets, the thread) | 14513.213 / 9111.666 | 14513.213 / 9111.666 | 0.02, -0.77, -0.01 | -0.03, -0.77, -0.13 |
| 3 (one offset, the thread) | matches its state (7.6e-6) | 14523.755 / 9134.959 | its state's 0.02, -0.76, -0.01 | -0.11, -0.76, -0.11 |

The volume and the area stay the same to 0.001 mm³ and mm². The centre
of mass, as `geometry::mass_properties` measures it, moves 0.13 to
0.16 mm across the thread's axis (the axis is y). For the body's size of
24.4 mm that is 6.7e-3, and the history's match (`Sig::matches`) allows
1e-3. So none of #4's definitions matched, and #4 fell back to the stored
body. The joined faces themselves lie on the file's within 0.01 mm,
apart from 3.7 % of their area at the thread's end. That part is
definition 1's own 0.18 mm, the offset it leaves out, and the plain run
has it too. #9 then threads the stored body's face. Its definitions 2
and 3 size that face by offsets and run past their 6 s share before
their threads finish, so they print no `thread-trace:` line: 6 lines
against the plain run's 8. A volume and area kept while the centre moves
across the axis is what an integral over a region moved along the
thread's screw surface gives. So the measure of the joined rational
faces is the suspect, not their geometry. This is not settled yet: it
needs a run. `geometry.thread_whole_faces` now prints, for the rounded
G 1 thread with its arcs joined, the centres of the two bodies and each
joined face against its pieces, also by OCCT's adaptive rule. The arcs
stay a face a turn by default.

**3282222f, the patterns with whole faces.** The patterns are not what
the whole faces slow down. The tapped holes' threads are:

| Item | whole faces | a face per turn | where the difference is |
|---|---|---|---|
| Hole5 (thread) | 1.59 s (5.64 s wall) | 1.13 s (1.85 s) | whole faces 2.42 s, of it 2.05 s checking the joined crest |
| Hole6 (thread) | 3.44 s (15.52 s) | 1.54 s (4.08 s) | whole faces 2.27 s, of it 1.81 s checking the joined crest |
| #20, face copy | 5.80 s | 3.88 s | changes found 4.26 / 3.94 s, copies united 2.14 / 1.47 s, cut 2.65 / 2.65 s |
| #32, threads remade at each copy | 5.46 s | 6.39 s | 0.34-0.39 s a copy / 0.20-0.49 s |
| #33 | 6.60 s | 6.24 s | its threads 3.1 and 3.9 s / 4.2 and 4.4 s |

Each thread joins its grooves' pieces first: 43 pieces into the two
flanks and the root in 0.19 s, checked in 0.12 s. Then it joins the
crest: 14 pieces of the bored hole's wall into one cylinder face over
all the turns, in 2.2 s, of which 2.05 s is the check. OCCT's checker tests
whether each outline crosses itself (`BRepCheck_Wire::SelfIntersect`).
It intersects every two curves of the outline whose boxes overlap, at
1e-10. On the unrolled cylinder the crest's two long helices run
diagonally, so each one's box covers the other, and they are intersected
in full. The flanks' long curves run along their surfaces' parameter
lines, and their boxes lie apart.

The thread checks its pieces before the join (`require_valid`, a turn
each, 0.03 s). A joined face's outline is made of those pieces' curves,
moved by whole periods and joined end to end. Two of its curves that
crossed would be two pieces' outlines crossing, which the pieces' check
and the body rule out. So the thread's join now leaves out that one step
(`join_surface_pieces`' `pieces_checked`, `geometry/src/face_join.cpp`).
It checks the rest as OCCT's checker does: the checker without its
geometric controls, then each edge's curves on each changed face. The
trace's line says `checked in … s (the pieces checked before, outlines
not crossed)`. Other callers keep the whole check.

| Wanted (mitcad#5395) | achieved / target | gap and cause |
|---|---|---|
| 63715f45's 6 against 8 thread lines explained | 1 / 1 | #9's definitions 2 and 3 on the stored body ran out of time |
| the joined arcs' cost named | 1 / 1 | not time: the measured centre of mass moves 0.13-0.16 mm, the match fails |
| 63715f45's arcs joined by default | 0 / 1 | waits for the centre's cause (mitcad#5398) |
| 3282222f's slowed operation found | 1 / 1 | the threads' check of the joined crest, 2.05 s and 1.81 s |
| that operation as fast as a face per turn | the check cut; its new time comes from the next bundle check | the copies' union of #20 (+0.67 s) is left as it is |

## The joined arcs' centre of mass: what the code rules out (mitcad#5398)

No run was made for this round: the probe goes into the bundle check.
The steps that make a rounded thread's joined arc face were read for
anything that could move a region of the face along its screw surface:

- `on_screw_surfaces` (`geometry/src/thread.cpp`) puts each piece on a
  segment of one screw surface over all the turns, with the curves of
  its edges projected onto that surface. OCCT's `Segment` keeps the
  surface's parameters and its weights, so every piece's surface is the
  same surface at the same parameters.
- `one_surface` (`geometry/src/face_join.cpp`) cuts neighbouring pieces in
  the middle of their overlap and puts their poles end to end. The weights
  at the cut agree (factor 1), so the joined surface is the pieces'
  surface again, at their parameters. `join_faces` keeps the pieces' own
  curves on it.
- `join_edges` joins the long edges between the flanks and the arcs end
  to end. This happens only with the arcs joined: before, each arc piece
  ended them. The edges' curves in space and on both faces get the same
  new parameters, piece by piece, and OCCT's same-parameter step checks
  them.
- `face_integral.cpp` integrates the joined face and its pieces in the
  same direction (across the arc's rational spans, in quarters). Each
  integral starts at the face's own first parameter, and the parts of
  the region outside the face cancel round a closed outline. Its result
  does not depend on where the face's pieces end.

None of these moves the region, so the code alone names no cause.
`geometry.thread_whole_faces` prints `probe:` lines for the rounded G 1
thread with its arcs joined, on every run. For each joined face they give:

- the volume integral about the origin, by MitCad's measure and by
  OCCT's adaptive rule, of the pieces and of the whole face;
- the surface, and how far the pieces' surfaces lie from it at the same
  parameters;
- the face's region on its surface (its area and centre in the parameter
  plane);
- each curve of its outline against the edge's curve in space.

A difference in the region or the curves points to the join. A
difference between the two measures of the same face points to the
measure. If neither differs, the test does not reproduce the
import's 0.13-0.16 mm, and the cause lies in what the import does with
the thread's body.

## Fillet1's slow kernel build written for the OCCT lab (mitcad#5461)

Making Fillet1's single 15-19 s fillet build of 48 or 56 edges faster
(see "Fillet1's definition 1, try by try" above) is a port patch's
work, and the lab needs that build's own input: the body as the foot
corners' pass gives it to the kernel, its edges in the order they are
added. Up to now only the outermost fillet's input could be written
(`MITCAD_DRESSUP_DUMP`, the body with all 62 edges, not the pass), and
the slow build only shows in the tries' times.

`MITCAD_DRESSUP_DUMP_BUILDS=<seconds>` writes each kernel build of
`round_edges` that took at least that long, once it ends, however it
ends (built, failed, stopped by a cancel): the body it was given and a
DRAW script that runs that very rounding with `mitcadblend` and times
it ([development.md](../../../docs/development.md), the environment
variables). The time is the only filter: the import makes 42 builds of
Fillet1 of 40 edges or more, most of them failing within a second, and
only the long ones are wanted. A build that is not written costs one
clock reading.

`cli.f3d_edit_reported` sets it to 5 s for Fillet1 (F35) on its import
(into its work folder's `dump`) and on its edits (`dump-edits`) and
prints the `dressup-dump:` lines, so the next bundle check leaves the
48-edge build of the import and the 56-edge build of the edits beside
its log. The outermost fillet's inputs are written there too, one body
for each time Fillet1 is evaluated. From these the lab case is made: the
build timed alone, the functions its time goes to named, and the port
patch measured on it.

**Where the time went.** Bundle-dev-1060's check left the import's
48-edge build (17.3 s there) and the edits' 48- and 56-edge builds (15.2
to 17.8 s). In the OCCT lab (case `5461-reported-rounding-48-and-56-edges`)
they took 14 s alone. A sampling profile, made inside DRAW because the
machine allows neither `perf` nor attaching a debugger, put 95 % of that
in one place. Two corners where a smaller rounding rides over a larger
one's blend to the face at the end (`PerformRideOnStripeAtEnd`, port
patch 1728) search for the furthest section the ride reaches by
bisection, some 33 tries each. Every try approximated its walked surface
(`CompleteData`, `BRepBlend_AppSurface`): near the end, which is a fold,
the approximation ran to 5000 pieces and failed (2 s a try, three tries
per corner), and the other tries took 0.06-0.15 s each. Then the ride was
put on the fold's exact section (`rideFoldEnd`) and walked again, and
every try's surface was thrown away. The walks themselves took some
30 ms.

**The fix** (port patch 5461): the tries walk alone, the fold's section
is found from the walk's own end, and only the ride to it is
approximated. The two builds take 0.45-0.7 s instead of 12.5-18 s, with
the same faces, edges, volume and area, and the same fold sections. A
ride whose end is not a fold is searched as before. Fillet1's
evaluation, 18-22 s of which these builds were 15-18 s, should drop to a
few seconds in `cli.f3d_edit_reported`. Its dump of builds of 5 s or more
then writes none, and its trace's `F35 rounding, … 48 edges` lines show
the new time.

## 3282222f after its replay: the threads' whole faces in the comparison, one cut not two (mitcad#5494)

With mitcad#5394, 3282222f still spent about 20.4 s after its replay in
bundle-dev-1061 (check-a 20.41 s, check-b 20.47 s), against its row's
15 s. The trace of check-a shows where:

- **F2.b0's comparison, 10.69 s.** It measured 474 of the replay's 1763
  points in 2.11 s and 491 of the file's 1830 in 4.41 s: 4.5 and 9 ms a
  point, against 0.06 ms a point for the 195-face body beside it. The
  other 4.2 s are the two sides' setup (the points sampled, the faces'
  areas, the classifiers), which the trace did not show until now. The
  body's ten seconds then ran out, and three quarters of its points were
  never measured.
- **Why its points are slow (item 1).** It is the cost of mitcad#5395's
  whole faces, here in the comparison rather than in the features. Since
  mitcad#4833 a modelled thread's flank is one spline face over all its
  turns: one span of degree 1 across, 167 spans of degree 7 along. Its
  bore wall is one cylinder face bounded by two helices of as many spans.
  The 0.001 mm resolution of mitcad#5394 stops the search once a face
  gives a point that near. But the faces are tried nearest box first,
  and a thread face's box holds every point of its bore and of the faces
  near it. Each point that tried a thread face ran the surface's gradient
  search over its whole grid: 44 by 1001 points (`Extrema_GenExtPS`, a
  B-spline's parameters capped at 1001, mitcad#235), all of them every
  time. Each minimum found was classified with `BRepClass_FaceClassifier`,
  which walks every edge's curve, the helices included. A point that no
  face found within the resolution (the edges' midpoints, whose feet lie
  on the faces' boundaries) also ran the projections of the edges near
  it, and a helix's projection samples every one of its spans.
- **The fix.** With a resolution, `compare`
  (`geometry/analysis/src/compare.cpp`, `SurfaceDistance`) now first
  searches quickly the faces and edges whose boxes lie within the
  resolution, the only ones that can give a distance within it:
  - an elementary face by its closed-form projection;
  - a free-form face by the descent from the nearest of its seeds. A
    spline of many spans now gets two seeds a span that way, up to 401,
    so that the nearest seed lies on the point's own turn;
  - an edge by a descent along its curve from the nearest of its points,
    four a span.

  Only a point the quick search does not find within the resolution is
  searched in full, as before. Every distance is to a point of the
  shape, so a measure never reads less than the true distance. A face's
  classification now uses its outline as polygons, set up once
  (`BRepTopAdaptor_FClass2d`). Within the polygons' deflection it still
  classifies exactly. No limit is raised. Test:
  `test_compare_quick_search_of_a_many_span_side` in `geometry.analysis`,
  a prism whose side is one spline face of 60 spans: against its copy
  every point is measured within the resolution, and moved 0.05 mm it
  reads the largest distance the kernel's own resolution reads.
- **Where the time goes now.** With `MITCAD_IMPORT_TRACE`, each
  comparison prints a `geometry: compare:` line before its `deviation of`
  line. For each side it gives the setup's time and the points measured,
  split by how each was found: at a vertex, by the quick search, or
  searched in full (the elementary faces', free-form faces' and edges'
  searches, with their counts and times). It also gives the time of the
  volumes. The next bundle check's trace shows whether F2.b0 now measures
  all its points, and what its setup costs.
- **The cuts (item 2).** Only one of F2.b0's two trace cuts ran. The
  cuts' 4 s per body are on the import's clock, which ran at about half
  the wall clock's pace under the check's load. The first cut, the
  replay's body less the file's, used the body's 4 s (about 8.4 s on the
  wall clock: the time between the comparison's start and its rows, less
  the comparisons). The second found its deadline already passed and
  never started, but gave the same words, "the cut was stopped after
  4 s", so the trace read as two cuts of 4 s each. It now says "the cut
  was not started: the body's first cut used the trace's 4 s for a body"
  (or the stop's words; `TraceCuts::why_not_started`). Test:
  `refs::trace_cut_tests`. Why the first cut does not finish is not
  settled without a run. The two bodies lie within 0.0001 mm of each
  other everywhere they were measured, and the exact cut has to
  intersect nearly coincident faces, the threads' whole spline faces
  among them. That cut and its fix are mitcad#5505.

## The joined arcs' centre checked (mitcad#5398, second round)

A passing test's output is not kept by the bundle check, so the probe's
lines above were never read. This round makes the test check what the
ticket asks for, so its output comes back whichever way it goes:

- `geometry.thread_whole_faces` checks the rounded G 1 thread's centre of
  mass with its arcs joined against a face a turn's within 1e-4 of the
  body's size, as its other cases. The check comes after the probe's
  lines. If the test reproduces the import's offset, it fails, and its
  last lines are the probe's: each joined face against its pieces.
- The probe also measures each joined face and its pieces with the
  direction across forced to u and to v (`analysis::detail::Across`, which
  every measure leaves at `Auto`), and prints the direction the measure
  chose and the boundary points it clamped to the face's bounds. The
  measure goes across the direction with fewer cuts. A piece of one turn
  has few cuts along the helix's v, and the face over all the turns has
  many, so the two may be integrated across different directions. If only
  one direction differs from OCCT's adaptive rule, that direction's
  integration is at fault.
- The join was read again for this round. `one_surface` cuts each piece
  of the screw surface at the middle of its overlap with the next. The
  rational weights meet with a factor of 1, and the joint's knot is
  removed within 1e-9. The joined surface is the screw surface at its own
  parameters. `join_edges` gives the joined edge's curve in space and its
  curves on both faces the same scales piece by piece (`speed_scales`).
  Neither moves a region along the surface.

A rounded thread's arcs stay a face a turn by default
(`ThreadOptions::join_arcs` off): the design's two rounded threads would
fall back with them joined until the cause is fixed.

## The probe's output read: the joined thread faces are not the cause (mitcad#5398)

The orchestrator ran `geometry.thread_whole_faces` once for this round.
The test reproduces the offset on its own rod: with the arcs joined, the
G 1 thread's centre of mass lies 0.0115 mm from a face a turn's (5.3e-4
of the size). The volume and area agree within 1e-7, and the centres'
coordinate along the axis is the same. The new check fails, as it
should.

The seven joined thread faces (two flanks, four arcs and the crest's
cylinder) were each compared with their pieces:

| Measured | Result |
|---|---|
| MitCad's volume integral about the origin, the whole face against its pieces | the same to 1e-7 of their moments, on every face |
| the same, across u and across v forced | the same either way; the pieces' and the whole's choice of direction makes no difference |
| the joined surface against the pieces' surfaces at the same parameters | 4e-14 to 7e-13 mm apart |
| the face's domain in its parameter plane (area and centre) | equal to every printed digit |
| each edge's curve on the face against its curve in space | 4e-8 to 1e-7 mm apart; no point clamped to the face's bounds |
| OCCT's adaptive rule | unreliable on these faces: its volume of the whole body is 3 mm³ off, its centres 0.1 mm off. It gives no evidence here. |

So neither the join of the thread's faces nor their measure moves the
centre. Two things were not compared:

- the two faces not named after the thread: the rod's end planes. Their
  edges with an arc face were joined by `join_edges` too: one arc face's
  edge on an end plane has the range 0..9.95 of a run of pieces put end
  to end.
- the point the body's integrals are taken about: the mean of its
  vertices (`reference_point`, `geometry/analysis/src/common.cpp`). It
  differs between the body of a face a turn and the whole body. A closed
  body's totals do not depend on it, but faces that do not close (an
  edge whose curves on its two faces bound different regions) make them
  depend on it.

The probe now prints every face of the whole body against its pieces,
about the origin and about the whole body's vertex mean. It prints the
two bodies' totals about the origin and about each vertex mean. For any
face that differs, it prints the edges of the face and of its pieces,
each with whether its curve on the face is stored or made anew from the
curve in space (as OCCT does on a plane). The next run tells which of
the two it is.

## The cause: the measure left out the helix's knots (mitcad#5398)

The second probe run (also approved by the orchestrator) gave every
face's integral about the origin and about the whole body's vertex
mean:

| Measured | The pieces' body | The whole body |
|---|---|---|
| totals about the origin | -355.05, -153.54, 66441.50 | the same |
| totals about the pieces' vertex mean | the same | 960.90, -2507.43, 66441.50 |
| totals about the whole's vertex mean | the same | -473.00, -158.69, 66441.50 |
| the end planes and the flanks, against their pieces | the same about both points | |
| the four joined arcs, against their pieces | the same about the origin; mass the same about the vertex mean | moments across the axis 21 to 38 off about the vertex mean, along it the same |

A closed body's totals are the same about any point. The pieces' body
keeps them; the whole body's change with the point, through its four
joined arcs only. The measure's cost line names why: each arc was
integrated across one piece along the helix (`pieces 1 x 4`). The arc's
surface is a B-spline of degree 7 along the helix, with simple knots.
OCCT's `NbIntervals(GeomAbs_CN)` gives such a B-spline one interval,
because `LocalContinuity` counts a degree four or more above the knots'
largest multiplicity as CN (`GeomAdaptor_Curve`, the same in
`Geom2dAdaptor_Curve`). So the measure (`face_integral.cpp`,
`surface_breaks`) found no knots along the helix. It integrated the joined
arc, 5.6 turns, along the helix with 18 points in one piece; a piece of
one turn got the same 18 points over one turn.

About a point on the axis, the volume integral and its moments vary
along the helix at most once a turn, and 18 points over 5.6 turns still
give them to about 1e-7. About a point off the axis, terms such as
x times the normal's x component vary twice a turn, and 18 points do
not resolve 11 periods. The body's measure is taken about its vertex
mean, which lies off the axis. So the joined body's centre of mass moved
across the axis (0.0115 mm on the test's rod, 0.13 to 0.16 mm in the
design, whose vertex mean lies farther off) while its volume, area and
centre along the axis stayed.

The fix is in the measure. `surface_breaks` and `curve_breaks` take a
B-spline's own knots: the surface's, an extrusion's or revolution's
basis curve's, an offset's basis, a boundary curve's, and a periodic
one's over every period the face reaches. OCCT's intervals are kept for
the other geometry. A cubic's knots were already breaks, so the rule is
now the same for every degree. Each knot span takes its points. The
direction across is then the arc's (a few rational quarters), and the
helix's knots split the boundary curves along it. This affects any
B-spline face of degree 5 or more with simple knots: its integral now
takes as many pieces as a cubic's of the same knots. The bundle check
shows the time this costs.

`geometry.thread_whole_faces` checks the joined arcs' centre within 1e-4
of the size, with exactly 7 groove faces.

With the arcs joined by default, bundle-dev-1066 imported 63715f45 with
#4 (Thread1) parametric and verified, its arcs whole: the measure's fix
works there. #9 (Thread3) fell back, out of its time:

| #9, definition | a face a turn (dev, the same check) | arcs joined (this branch) |
|---|---|---|
| 1 (the thread alone) | 1.02 s, deviates (the file sizes the face) | 1.23 s, deviates the same way |
| 2 (two offsets, the thread) | 5.54 s | 6.01 s, not finished |
| 3 (one offset, the thread) | 3.54 s | 6.01 s, not finished |
| the item | parametric in 8.68 s | fallback in 7.94 s |

The cause is not the thread, its join or its measure. #9's threads take
1.2 to 1.9 s either way, and the join 0.02 to 0.04 s. Definitions 2 and
3 first offset a face of the body #9 threads, and that body carries #4's
thread. With #4's arcs a face a turn, the geometry kernel's offset of the
body (`offset_chosen`'s first way, `geometry/src/faceops.cpp`) fails
after 1.6 to 1.9 s, and the regions the faces enclose then move them in
0.9 s. With #4's arcs joined, whole rational faces over all the turns,
the offset of the body has not ended, built or failed, when the
definitions' 6 s are up (no `offset faces trace:` line for it). The
earlier probe run without the measure's fix (bundle-dev-1016) shows the
same 6.0 s for both definitions.

So the arcs stay a face a turn by default (`ThreadOptions::join_arcs`
off), and the design's row keeps its probe (`MITCAD_THREAD_JOIN_ARCS=1`,
which now shows that offset's time) and its face difference of 48.
Joining them by default needs the offset of a body carrying a rounded
thread's whole arcs to end (built or failed) as soon as with the arcs a
face a turn; that is a follow-up.

| Wanted (mitcad#5398) | achieved / target | gap and cause |
|---|---|---|
| the face whose measure differs found | 1 / 1 | the four joined arcs, about any point off the axis |
| its geometry or its measure | 1 / 1 | the measure: no breaks along a degree-7 helix |
| the cause fixed in the measure, no tolerance widened | 1 / 1 | the B-splines' own knots; #4 verified with its arcs joined |
| the centre checked with the arcs joined | 1 / 1 | the test checks 1e-4 of the size |
| arcs joined by default | 0 / 1 | the kernel's offset of a body carrying them outlasts #9's sizing definitions (follow-up) |
| 63715f45's threads parametric with the arcs whole | 1 / 2 | #4 yes; #9 out of time, the cause above |

## Whole thread faces checked again after their thread (mitcad#5491)

After mitcad#5395 the thread itself is no longer where 3282222f's whole
faces cost time. The kept traces of bundle-dev-1060 (slot check-b) and
bundle-dev-1062 (slot check-a) were read: `3282222f.trace` with whole faces,
`3282222f.probe.trace` with a face a turn. No run was made for this.

| Item, step | whole faces (1060 / 1062) | a face a turn (1060 / 1062) |
|---|---|---|
| Hole5, translated | 0.33 / 0.41 s | 0.42 / 0.36 s |
| Hole5, its thread (`thread-trace: F11`) | 1.12 / 1.08 s | 0.59 / 0.57 s |
| Hole5, item | 1.20 / 1.30 s | 1.10 / 1.07 s |
| Hole6, translated | 3.49 / 3.41 s | 1.07 / 1.10 s |
| Hole6, its thread (`thread-trace: F13`) | 1.41 / 0.91 s | 0.62 / 0.63 s |
| Hole6, definition evaluated ahead | 0.84 / 0.84 s | 0.65 / 0.66 s |
| Hole6, item | 3.39 / 3.10 s | 1.75 / 1.83 s |
| C-Pattern6 (#20), the features' changes found | 3.21 / 2.77 s | 2.63 / 1.92 s |
| C-Pattern6, the copies united | 2.24 / 1.80 s | 0.94 / 0.81 s |
| C-Pattern6, the cut | 2.47 / 2.13 s | 1.79 / 1.74 s |
| C-Pattern6, item | 7.18 / 6.61 s | 4.78 / 4.40 s |

**Hole6.** Its extra time is in reading its inputs (`translated`), 2.3 s
more than a face a turn. Its thread and its evaluation are only 0.2-0.3 s
slower. Reading a tapped hole's inputs makes the hole on its own to read
its walls' cylinders and measure the thread's angle on them
(`hole_thread_angles`, `hole_walls`), once for each of its two decoded
definitions. Each time, the hole is cut into the face both holes start
from (the end of the locating block cut), and then taken back. The body
already holds Hole5's thread there. The cut checks its result where it
changed (`is_valid_where_changed`): the top face it changed, and the
faces that meet that face at a vertex. Among those are Hole5's crest and
flanks, so the checker checked them again in full. On the crest (the
bore's wall over 14 turns, a cylinder) it intersected the two long
helices of its outline with each other at 1e-10. That is the step that
took 2.05 s in Hole5's own check before mitcad#5395. With a face a turn,
only the top turn's pieces meet the top face, and those are small. That
run's 1.10 s goes to the face merge after each cut: it tries to join
Hole5's 28 pieces of one surface and leaves them apart (3 402 `left
apart` lines in its trace, none with whole faces). Hole5 has none of
this: no thread lies in the body before it, and its own check was cut
in mitcad#5395.

**C-Pattern6.** The same checks, on the pattern's own operations. Finding
the features' changes (`feature_changes`, `removed_material`) clips the
bodies before and after Hole6 to a box round it, and cuts the one from
the other. The clip changes the top face, so Hole6's crest is checked as
its neighbour. The cut's tool, a compound of the clipped pieces, was not
marked valid, so its crest was checked as a changed face. The copies'
union (`geometry::unite`) checked the whole union, three crests. The cut
of the united copies from the body checked each copy's faces as changed
faces (a tool's faces were never taken as kept), and the crests of Hole5
and Hole6 as neighbours of the changed top face.

**What changed** (`geometry/src/util.cpp`, `boolean.cpp`, `pattern.cpp`,
`removed.cpp`, `face_copy.cpp`):

- The check where a result changed checks a face it only sees as a
  neighbour (kept as it was, meeting a changed face at a vertex) without
  testing whether its outlines cross. It checks those faces apart from the
  changed ones, without the checker's geometric controls, and then each
  of their edges' curves on them as the geometric control of edges does.
  The checker checks face by face, so only that one test is left out. The
  input's check found the face's unchanged outlines not crossing. The
  boolean's trace says how many such faces it checked
  (`checked=<n>-faces(<k>-near)`).
- A boolean's tool that the checker found valid gives its faces as kept,
  as its targets do (turned over in a cut), with the same check for
  curves the merge wrote anew (`detail::FaceCurves`).
- A union of shapes all found valid checks itself where it changed, with
  their faces as kept.
- The material removed between two bodies marks its cut's tool valid when
  the clipped pieces it is made of were found valid. Renaming the removed
  pieces as whole faces (`named_as_wholes`) keeps the mark.

The whole faces stay as they are. No step is approximated. Each check
now leaves out only what an earlier check of the same faces already
answered.

| Wanted (mitcad#5491) | achieved / target | gap and cause |
|---|---|---|
| where Hole6's extra time goes, and why not Hole5's | 1 / 1 | its two cuts of the hole on its own (reading its walls) checked Hole5's whole crest again as a neighbour of the top face |
| where #20's extra time goes | 1 / 1 | the same checks: the clip and cut of the features' changes, the copies' union checked whole, and the cut of the copies |
| cut at its cause, whole faces kept | 1 / 1 (measured in mitcad#5855) | `geometry.thread_whole_faces` (`test_cut_beside_whole_thread`) shows the neighbours counted and the results valid under the whole check |
| Hole6 and #20 within about 10 % of a face a turn | 1 / 1 (measured in mitcad#5855) | bundle-dev-1164 and 1165: see [the measurement after mitcad#5491](#whole-thread-faces-measured-after-mitcad5491-mitcad5855) |

## 3282222f's trace cuts of F2.b0: where the time goes (mitcad#5505)

The probe `cli.f3d_trace_cut_probe` (bundle-dev-1066) and OCCT's pave
filler timed step by step in the OCCT lab, on F2.b0's dumped final
bodies (the replay's 106 faces against the file's 106):

- OCCT's cut alone takes 15 to 20 s each way on a check node, exact or
  with a fuzzy value from 0.0001 to 0.01 mm. Its edge/face step takes
  2.6 s and its face/face step 2.7 to 3.4 s. Building the section edges
  (`BOPAlgo_PaveFiller::MakeBlocks`) takes 10 to 19 s. In the lab the
  file's body less the replay's ran past 4 GiB of memory. In the check's
  import the first trace cut was stopped by the memory stop, at 60 % of
  the import's 4 GiB.
- Of MakeBlocks' time, 9.2 s go to `PutBoundPaveOnCurve`: checking the
  ends of the section curves on both faces, about 7000 times. Each check
  takes about 1 ms to project onto a thread's whole spline face and about
  1 ms to classify. Another 1.5 s go to checking the curves' pieces
  (`IsValidBlockForFaces`). There are 2470 section curves from 810 pairs
  of faces. About 80 of the pairs are a thread's whole face of one body
  against the other body's bore (cylinder or cone): the two touch
  tangentially along the thread's crest and root helices, and each such
  pair gives 14 to 34 curves, each helix found twice. Not one of these
  curves becomes a section edge. They lie on edges both faces already
  have.
- So both cuts cannot fit in the trace's 4 s for a body, the import's
  clock running at about half the wall clock's pace under a check. Even
  without MakeBlocks' time, the edge/face and face/face steps of the
  bodies' near-coincident faces take about 7 s a cut. That is a property
  of the kernel's exact boolean on two bodies that coincide within
  0.0001 mm over modelled threads, not of the trace's code.
- The exact cut of the replay's body less the file's is not right
  either: among its 16 solids are three of -4.44 mm3, turned inside out.
  The kernel's cut finds a solid inside the tool kept (mitcad#4039) and
  tries again.
- The file's body less the replay's rightly leaves nothing. The file's
  bores are 0.0001 mm wider (8.7376 against 8.7375) and its tapers about
  0.00003 mm wider, so the file has less material there, and nowhere
  more beyond the tolerance. The "23.3 mm3 larger" is the volume
  integration's noise. The same bodies measure 10119742.08 and
  10119723.01 mm3 by the import's mass properties, 10119726.01 and
  10119749.34 mm3 by OCCT's default integration, and between 10117100
  and 10121700 mm3 by its adaptive integration at different precisions.
  The two methods do not even agree which body is the larger.
- The kernel's cut of the file's body by the replay's still failed with
  "the cut leaves nothing of a body that the tool does not enclose".
  Six of the file's vertices, where its tapped bores meet the round wall,
  lie 0.00014 mm outside the replay's body. OCCT's solid classifier, even
  with a tolerance of 0.01 mm, put them outside. `detail::lies_within`
  now measures a point the classifier puts outside to the tool's faces.

## 3282222f's trace cuts of F2.b0: inside-out pieces, section curves and memory (mitcad#5583)

Found in the OCCT lab on F2.b0's two dumped final bodies (a the replay's,
b the file's), OCCT's pave filler and builder traced step by step.

- **The inside-out pieces** (port patch 5583, ProjLib). Each tapped bore
  has quarter cones that end at their apex. Their generatrix edge in the
  file's body is a B-spline ending 1e-13 mm from the apex, and the two
  bodies share it as one common edge. The cut builds that edge's p-curve
  on the replay's cone by approximation, from the cone's parameters of
  points along the curve. At the apex the cone's U is not defined, and the
  parameters gave the angle of the 1e-13 mm offset: 6.19 rad where the
  generatrix lies at 4.71. So the p-curve ran diagonally across the face,
  the edge's tolerance grew to 1.06 mm, no point could be found inside the
  face, and the four pairs of cones with the same edges were not found the
  same face. The angle test at a shared edge then took each of the file's
  cones as inside the replay's body (a point classification says on its
  boundary), and the split of the replay's body made four extra pieces
  between the two cones: three of -4.44 mm3, turned inside out, and one of
  1.98 mm3. With U at the apex taken where the curve leaves it, the cones
  are found the same face. The cut of a less b gives the 12 films where
  the replay's bores are 0.0001 mm narrower (0.091 and 0.092 mm3 each,
  1.098 mm3 in all, all of positive volume), b less a gives nothing, and
  both results pass the self-interference check.
- **The section curves on shared edges** (port patch 5583, BOPAlgo). A
  section curve that lies, at its ends and at three points between them,
  on pave blocks both faces already have gets no end vertices of its own
  (`PutBoundPaveOnCurve`), as none of them becomes a section edge.
  Single-threaded, MakeBlocks' loop on a less b took 3.2 s in place of
  11.7 s: 1218 end checks (2.2 s) in place of 2470 (9.8 s). On b less a
  the end checks fell from 2470 (14.2 s) to 614 (1.5 s). The results are
  the same. What remains of a cut is the edge/face step (about 6 to 9 s
  single-threaded, 2.8 to 3.9 s on 4 to 20 threads) and the face/face
  step (20 to 31 s single-threaded, 4.8 to 9.6 s on 4 to 20 threads) on
  faces that coincide within 0.0001 mm, so both cuts still do not fit in
  the trace's 4 s for a body.
- **The memory**: the vertex/face and edge/face steps run on all cores,
  and each thread has its own `IntTools_Context`. Each context builds a
  point-on-surface projector for each face it projects onto
  (`GeomAPI_ProjectPointOnSurf`, whose `Extrema_GenExtPS` sampling grid
  is built at the first projection). For each of the modelled threads'
  B-spline faces (2 x 176 poles, about 170 spans along the helix) that
  grid takes about 11 MB, 350 MB for the context's 260 projectors in all.
  So the cut's memory grows with the threads: b less a peaked at 0.52 GB
  single-threaded, 1.53 GB on 4 threads, 2.52 GB on 8 and 3.8 GB on a
  node's 20. The main heap stayed at 15 to 300 MB; the memory is the
  threads' own.
- `cli.f3d_trace_cut_probe` now runs only OCCT's exact cut each way on the
  dumped bodies, prints each stage's time and fails when a cut stops,
  fails or gives a solid turned inside out. The kernel's cuts, the fuzzy
  cuts and the face pairs' probe are left out.

## The offset of a body carrying a rounded thread's whole arcs (mitcad#5517)

With mitcad#5398's measure, 63715f45's first rounded thread (#4) comes in
with its arcs joined. Its second (#9) still falls back: its definitions 2
and 3 first offset a cylinder face of the body that carries #4's thread
(`offset_face`, -0.972 mm), and that offset does not end within their
6 s. No run was made for this round. The kept traces of the bundle
check of bundle-dev-1066 (the design's own run with the arcs a face a
turn, and the run with them joined) show:

| The offset of the cylinder face, -0.972 mm | arcs a face a turn | arcs joined |
|---|---|---|
| the body's faces | 54 | 31 |
| the moved face's edges | a cone (convex) and a plane (concave), none of #4's | the same |
| the kernel's offset of the body | failed after 1.58 to 1.90 s, with an exception without words | no line before the 6 s ran out |
| the regions the faces enclose | built in 0.87 to 0.98 s | not reached |

#4's joined arcs are rational B-splines of degrees 2/7 and 77 to 82
simple inner knots (3x85 to 3x90 poles), so continuous in their sixth
derivative; the flanks are polynomial ones (2x87 to 2x91 poles), whole in
both runs. With the arcs joined, the eight long edges between the flanks
and the arcs run over all the turns (`edges: 8 runs, 8 joined`); a turn
each before.

What the code rules out, and what it leaves:

- **MitCad's preparation is not it.** `move_faces` copies the body, makes
  closed straight seams lines, lowers false creases of B-spline faces that
  are only C0 by their knots and splits faces on offsets of C1 surfaces.
  The joined arcs are neither, so they pass through unchanged; the face
  that moves is a cylinder.
- **The kernel rebuilds every face, the far ones too.** OCCT's
  `BRepOffset_MakeOffset` offsets each face (`MakeOffsetFaces`), those at
  distance 0 too. A B-spline face at distance 0 gets a general offset
  surface (`BRepOffset::Surface`), whose edges get no 3D curve there; they
  are approximated again on that surface at the end
  (`EncodeRegularity`, `BRepLib::BuildCurve3d`). The arcs meet the
  flanks tangentially, which the kernel's analysis reads within 0.1 rad
  (`ChFi3d::IsTangentFaces`), so those two should not be intersected with
  each other. Faces that meet at a sharp edge
  are intersected with each other's enlarged faces (`Intersection3D`).
  Then each face's edges are intersected in its parameters
  (`Intersection2D`), and its loops are built (`MakeLoops`). Each of these
  steps works on a whole face over all the turns once the arcs are joined.
  The code alone does not tell which of them is the one that does not end.
- **The plain run's failure has no words.** The trace's line ended
  `failed after 1.58 s: `: the kernel threw an exception with an empty
  message. The cause of that failure is the same question one step
  earlier: which step of the kernel threw.

So the trace now answers it on the next bundle check:

- `move_faces` writes, with the import's trace, the kernel offset's faces
  in the order its `Making offset faces` takes them (each face's number,
  surface, a B-spline's degrees and poles), each step the kernel reports
  its progress from as it enters it, each piece of its work of a quarter
  of a second or more, and its end (built, not done with its error, or
  stopped) with its six longest steps and its last progress
  (`detail::StepWatch`, [development.md](../../../docs/development.md),
  the environment variables). A run that never ends still shows the
  step it went into. Work after the last progress (the 3D curves and the
  continuity of the edges, `EncodeRegularity`; the tolerances) reports
  none: the end line's seconds past its last progress are that work.
- A way of the offset that fails with an exception without words now
  names its kind (`the kernel threw <type> without words`).
- 63715f45's probe also writes each offset's exact input
  (`MITCAD_OFFSET_DUMP=f3d-designs`, into the designs' work folder),
  #9's body with #4's joined arcs among them. With it the offset runs
  alone in DRAW in the OCCT lab (`offsetparameter 1e-6 p i`,
  `offsetload`, `offsetonface`, `offsetperform`), where the function it
  spends its time in can be found and changed in a port patch.

| Wanted (mitcad#5517) | achieved / target | gap and cause |
|---|---|---|
| where the offset spends its time, step and faces | 0 / 1 | the steps left by the code; the trace and the input dump come from the next bundle check |
| the offset ending no later than with the arcs a face a turn | 0 / 1 | waits for the step |
| the arcs joined by default, the probe line removed, the face difference lowered | 0 / 1 | waits for the offset |

### Where it went, and OCCT port patch 5517

No bundle check after the trace's commits had the step trace yet (the
next one was cut from an older dev), but bundle-dev-1076's probe had
written the offsets' exact inputs, and the OCCT lab ran #9's (the body
with #4's joined arcs, 31 faces, the cylinder face 13 in DRAW's numbering
moved -0.972, every other face at 0; Skin, tolerance 1e-6, sharp joins)
alone, with the kernel's progress printed with its time:

| step of the kernel's offset | seconds |
|---|---|
| the check of the input, the analysis of the edges, the offset faces | 0.06 |
| `Intersecting offset faces` (`BRepOffset_Inter3d::ConnexIntByInt`) | 13.4 |
| of which the face pairs' intersections and enlargements | under 0.7 in all |
| of which four corner searches of `CreaseEdgeOnPiece` (port patch 4164) | 12.2 (3.3 each) |
| the rest, up to the exception | 0.05 |

The 4164 corner search: an edge of a crease split at a vertex (a circle
split where a seam passes) has its corner where a piece of its image
crosses the offset of a further face at its other vertex, the crossing
nearest to that vertex. (The corner's vertex lies on the circle of the
thread's major diameter, 16.53 from the axis.) Here the piece is the whole circle and the further
face a joined arc, one surface over all the turns (its offset at distance
0); the circle runs along the crest, which touches it once a turn, and
each `GeomAPI_IntCS` of the whole circle with the whole surface returned
356 or 1143 crossings in 3.3 s for the one nearest to the vertex. With the
arcs a face a turn the further face is one turn's arc, and the search is
short. None of it is MitCad's: the faces MitCad moves do not touch the
thread, and its own preparation passes the joined arcs through unchanged.

Port patch 5517 searches the crossing near the vertex first: within a
distance of it, from twice the pieces' nearest approach (or ten times the
vertex's tolerance) and four times as far each round, over the parts of
the pieces and of a bounded surface that hold every point within the
distance (both sampled once), until a crossing lies within the distance
or the whole was searched; a crossing found within the distance is the one
the search of the whole finds. In the lab the case's search took 0.12 s in
one round and found the same crossing (2.8e-8 from the vertex); the
offset ends in 0.96 s instead of 13.9 s, with the error it ended with
before (`Standard_ConstructionError` in `BRepOffset_Inter2d::ExtentEdge`,
also the error of the arcs a face a turn, then "the kernel threw
Standard_ConstructionError without words" in the trace). #9's definitions
then move the face by the regions it encloses, as with the arcs a face a
turn.

So the thread joins a rounded profile's arcs by default
(`ThreadOptions::join_arcs`, `MITCAD_THREAD_JOIN_ARCS=0` to leave them a
face a turn), 63715f45's row has no probe and its face difference is 3
(41 faces against the file's 38: the joined arcs take 45 faces off the 86;
derived from the threads' `whole=` counts, no run of this round).

| Wanted (mitcad#5517) | achieved / target | gap and cause |
|---|---|---|
| where the offset spends its time, step and faces | 1 / 1 | the 4164 corner search of a crease beside the thread's end, a circle against a joined arc's whole surface |
| the offset ending no later than with the arcs a face a turn | 1 / 1 | port patch 5517, 13.9 s to 0.96 s in the lab, the same failure |
| the arcs joined by default, the probe line removed, the face difference lowered | 1 / 1 | the design's row checked by the bundle check |

### The offset past the corner search: two more steps (second round)

In bundle-dev-1083 (dev's chain with port patch 5461) #9 still fell back:
its offset definitions ran out of their 6 s (8.1 s for the item). The
trace showed patch 5517 at work (`Intersecting offset faces` 0.8 s
instead of 13 s), but the offset did not fail in `ExtentEdge` there: it
went on through the loops and the history of the offset faces into
`Intersection3D` (`BRepOffset_Inter3d::ConnexIntByArc`, which intersects
the offsets of neighbours again once the faces are built) and stayed 6.3 s
on one of its edges, until the definition's time stopped it. A run of the
import with the offset's input dumped (request 1 of the run driver) wrote
the same body, byte for byte, as bundle-dev-1076; the lab's offset of it
read back from the text BREP still fails in `ExtentEdge`, whatever face is
moved: a curve on a face of an edge ends short of the other's range
(mitcad#4423's path, `FirstParOnPC > LastParOnPC`), and the text format
writes those ranges with 15 digits. So `MITCAD_OFFSET_DUMP` now writes the
input in the binary format too (`offset-<stamp>-<n>-input.bin`, DRAW's
`binrestore`), every number exact. For the diagnosis only, the lab passed
that failure by (the edge kept as it was) and timed the steps after it:

| step of the kernel's offset (lab, past `ExtentEdge`) | before | with 5517's second round |
|---|---|---|
| `ConnexIntByArc`'s intersections: ten flat ends of the thread with a joined arc's or flank's offset at distance 0 (`BRepOffset_Tool::Inter3D`'s pave filler) | 45 s (2 to 6 s each) | 0.07 s each |
| `MakeLoops`: the vertices on two edges sorted (`BRepAlgo_Loop`'s `Bubble`, an edge along the thread's end carrying 1338 vertices) | 4.3 to 4.6 s (about 2 s each) | under 0.05 s |
| the whole offset | 49 s | 2.9 s, the same shape (23 faces, the same volume) |

The two steps, now in port patch 5517:
- a B-spline or Bezier face offset by exactly 0 keeps a copy of its own
  surface (`BRepOffset::Surface`), as a plane or a cylinder gets one of its
  own kind, not a general offset surface at distance 0: the same points and
  parameters, but every evaluation of the offset surface (its normals) and
  every intersection with it was slower;
- `Bubble` removes duplicates by a map and works out each vertex's parameter
  once, then sorts stably, with the same order as before: it compared
  neighbours, asking both parameters again each time, millions of times
  for one edge.

| Wanted (mitcad#5517, second round) | achieved / target | gap and cause |
|---|---|---|
| does patch 5517 work on the chain with 5461 | 1 / 1 | yes: the first intersection step 0.8 s in bundle-dev-1083 |
| where the remaining time goes | 1 / 1 | `ConnexIntByArc`'s intersections with zero offsets of the joined faces, then the loops' vertex sort |
| the offset ending within its definitions' 6 s | 1 / 1 in the lab (2.9 s) | MitCad's own run is the bundle check's: the lab cannot read the body back exactly from the old dumps |

## The plate's boolean differences: the edge/face stage (mitcad#5280)

5ef2dbd5's 229-face plate is compared with the stored body by points and,
its sampled deviation being 0.0257 mm (over `BOOLEANS_ABOVE`, 0.01 mm),
by boolean differences, which never finished within the body's time. The
ctest `cli.f3d_compare_booleans_probe` (bundle-dev-1046) writes the final
bodies with the stored ones and times each stage of the cuts'
intersection on them alone (fuzzy 1e-4, as the comparison runs it, each
cut stopped after 30 s):

| stage | a - b | b - a |
|---|---|---|
| vertex/vertex, vertex/edge, vertex/face | 0.11 s | 0.10 s |
| edge/edge | 1.05 s | 0.83 s |
| edge/face | 31.96 s, stopped | 29.55 s, stopped |
| face/face | not reached | not reached |

Face/face is not where the time goes: its 3313 pairs of faces, each
intersected alone, took 12.2 s in all, none over 0.17 s. The other final
bodies, nearly coincident with the stored ones too but within 0.001 mm,
spend 0.06 to 3.1 s in their edge/face stage. The plate's two bodies differ
in two ways from those: they lie 0.0257 mm apart, more than the stored
body's edges' tolerance (0.007 mm) and far more than the fuzzy value, so
an edge of one runs along a face of the other at a distance about its
tolerance, the case in which the edge/face intersection looks for the
parts of the edge within the tolerance point by point; and the replay's
body carries edges of tolerance 0.084 mm and vertices of 0.168 mm.

Changed:

- The comparison (`geometry/analysis/src/compare.cpp`, `differences`)
  builds both cuts from one intersection of the two bodies, which is the
  same for both: a - b and b - a ran it twice, each time from the start.
  Of the time a pair of nearly coincident bodies spends on its booleans,
  the intersection is nearly all (building a cut from it took 0.1 s).
  This halves the booleans of every comparison that runs them; it does
  not bring the plate within its time, whose intersection alone takes
  over 30 s.
- The probe also times every edge of each body against each face of the
  other (`--edges`) and lists the most tolerant vertices and edges; a pair
  whose intersection stops is probed again with a fuzzy value of 0.03 mm,
  above the plate's deviation. The next check's figures name the edges the
  stage spends its time on, and whether the stage finishes once the
  near-coincidence lies within the fuzzy value.

(Since then the design's row accepts the plate's deviation, so these
booleans no longer run: 7.39 s after the replay, mitcad#6086;
[A row's accepted deviation](f3d-final-bodies.md#a-rows-accepted-deviation-mitcad5907).)

Open at the time: the plate was still over its 15 s after the replay. What follows
from the figures: where the slow edges are the replay's edges of large
tolerance, the cause is upstream, in the item that leaves them so; where
they are edges of either body along the other's faces at about their
tolerance, a comparison fuzzy value tied to the import's tolerance or to
the sampled deviation is the measure, a change of what the comparison
measures that is for the owner to decide.

## The trace cuts of two final bodies with modelled threads: memory and the parallel steps (mitcad#5635)

Measured in the OCCT lab on the dumped final bodies of mitcad#5583 (a
the replay's body, b the file's, 0.0001 mm apart over the modelled
threads), OCCT's pave filler timed step by step on a check node with 20
logical processors. Port patch 5635.

- **Memory.** Each thread of a parallel step had a context of its own,
  and each face/face pair one more. Each built its own point-on-surface
  projector of every thread face it met (`Extrema_GenExtPS`: the sample
  grid plus three more arrays of its size, about 11 MB a face) and its own
  curve/surface polyhedra of the face. A projector now keeps the grid's
  nodes alone and works through the grid row by row; the contexts of a
  parallel step and the face/face pairs share the grids and the polyhedra
  of a face. Peak memory of b less a:

  | threads | before | with the patch |
  |---|---|---|
  | 1 | 0.70 GB | 0.21 GB |
  | 4 | 1.53 GB | 0.24 GB |
  | 8 | 2.52 GB | 0.27 GB |
  | 20 | 3.96 GB | 0.36 GB |

  What still grows, about 8 MB a thread, is each thread's own working
  memory: its context's face classifiers and curve projectors (about 70
  face classifiers a thread in the edge/face step) and its heap.
- **The face/face step.** Of its 756 pairs, 32 are a thread face of one
  body against the other body's thread face, 0.0001 mm apart: no section
  curve comes of them, but the parametric intersection samples each face
  150 x 200 for its start points and finds about 4000 voxels both meshes
  pass through. For each it scanned all 30000 samples of each face; the
  samples are now indexed once (the same start points), 0.19 s a pair in
  place of 0.42. Another 48 pairs are a thread face against the other
  body's bore, touching along the crest and root helices: 31 to 34 curves
  each, 0.15 s a pair, all of them on edges both bodies have, dropped in
  MakeBlocks.
- **Times** (bfillds, the intersection; the build of the result takes
  0.2 to 0.5 s more). The nodes' load varies: with the patch b less a took
  5.8 to 10.0 s on 20 threads and 27 to 29 s on one, a less b 7.1 to 9.4 s
  on 20; the table's runs are those with the steps timed:

  | cut | threads | before | with the patch | VV to VF | EF | FF | MakeBlocks |
  |---|---|---|---|---|---|---|---|
  | b less a | 1 | 51.1 s | 27.1 s | 1.0 s | 5.8 s | 16.1 s | 2.1 s |
  | b less a | 20 | 12.1 s | 5.8 s | 0.26 s | 0.92 s | 2.06 s | 2.17 s |
  | a less b | 20 | not measured | 7.1 s | 0.22 s | 0.90 s | 2.09 s | 3.60 s |

  The results are the same: b less a nothing, a less b the 12 films
  (1.0976 mm3), both valid.
- **What keeps both cuts above 4 s** on 20 threads: MakeBlocks, which runs
  on one thread (2.2 s and 3.6 s; mitcad#5583 measured its parts); the
  face/face pairs of thread faces, whose start point search still fills
  its voxel grids from the 2 x 30000 triangles of the two sampled faces
  (0.17 s a pair, the same work for any two coincident meshes); the
  bore pairs' helix curves; and the parallel steps' tasks, which take 2.4
  times their single-threaded time on 20 logical processors (the
  face/face step's tasks 38 s of processor time against 16 s on one).

## The trace cuts of two final bodies with modelled threads: the edge/face and face/face steps (mitcad#5686)

Measured in the OCCT lab with patch 5635 on the same two bodies (a the
replay's, b the file's, 0.0001 mm apart over the modelled threads), the
pave filler's steps and each pair of the edge/face and face/face steps
timed apart (timers in the lab only), on a check node with 20 logical
processors. The nodes' load varies: the same build gave b less a in 5.1
to 6.5 s on 20 threads.

- **The edge/face step** (2007 pairs; 7 s single-threaded, 1.0 to 1.6 s
  on 20 threads). 176 pairs of a helix edge of one body against a thread
  face of the other took 5.1 s (0.03 s a pair) and 192 pairs of a circle
  against a thread face 2.7 s; the other 1600 pairs under 1 s. No common
  part comes of the helix pairs: the edge runs 0.0001 mm off the face
  along all its 20 turns, and the edge/face intersector divides its range
  and searches the distance to the face piece by piece, never within the
  tolerance and never far from it.
- **The face/face step** (756 pairs; 20 to 29 s single-threaded, 2.1 to
  3.4 s on 20 threads). Of b less a's 29 s on one thread, the
  intersection proper took 15.0 s, the curves' approximation 4.5 s and
  their tolerances (IntTools_FaceFace::ComputeTolReached3d, the deviation
  of each curve from its p-curves) 9.4 s. The 32 pairs of a thread face
  against the other body's thread face took 13.6 s (0.4 to 0.7 s a pair,
  all in the start point search, no section line). The 96 pairs of a
  thread face against the other body's bore took 12.9 s: 31 to 35 curves
  a pair along the crest and root helices, 0.1 to 0.45 s a pair to
  approximate them and 0.23 to 0.6 s for their tolerances.
- **What came of those curves** (MakeBlocks): all 2470 are dropped, their
  652 pave blocks found existing (no section edge is made either way).
  Before that MakeBlocks checked each curve on one thread: whether it lies
  on pave blocks both faces have (1.1 s), else whether each end lies in
  both faces, a projection onto a 20-turn thread face each (1.2 s for b
  less a, 5.0 s for a less b), and each pave block's middle
  (IsValidBlockForFaces, 0.7 to 1.1 s).

**The fix** (port patch 5635, extended): in a parallel run MakeBlocks
makes the first two checks for the curves of all pairs of faces at once,
in parallel, before its loop; the loop takes their results where their
inputs have not changed (the same curve tolerance, the same pave blocks
common to both faces, none of whose edges had its tolerance raised) and
checks again where they have. The results are the same: b less a
nothing, a less b the 12 films of 1.0976 mm3, both valid.

| cut, 20 threads | before | after | EF | FF | MakeBlocks |
|---|---|---|---|---|---|
| b less a | 8.1 s | 5.0 to 6.5 s | 1.2 s, 0.9 to 1.1 s | 2.9 s, 2.1 to 2.3 s | 3.1 s, 1.3 to 1.4 s |
| a less b | 9.9 to 10.2 s | 4.8 to 5.8 s | 1.3 s, 0.9 to 1.0 s | 3.4 s, 2.1 to 2.3 s | 4.5 s, 1.5 to 2.0 s |

(EF, FF and MakeBlocks: before, after.) Single-threaded nothing changed
(27.6 and 28.5 s on the node of the last runs). The peak of the lab's
script (both cuts) grew from 0.49 GB to 0.62 GB on 20 threads: each
thread's context of the checks builds its own face classifiers.

**What still keeps both cuts above the trace's 4 s** on 20 threads:

- *The face/face step, 2.1 to 2.3 s.* The 96 thread and bore pairs
  approximate and measure 31 to 35 curves each that run along edges both
  faces already share as common pave blocks (the edge/edge and edge/face
  steps found the helices common): 14 s of processor time for curves
  MakeBlocks then drops. Leaving them out needs the face/face task to know
  the pair's common pave blocks and to drop a walking line that lies
  within tolerance of them all along before it is approximated, with the
  tolerance MakeBlocks would raise the existing edges to (IsExistingPaveBlock
  reports the curve's) given another way. The 32 thread pairs spend 13.6 s
  of processor time searching start points on two meshes 0.0001 mm
  apart: every voxel both meshes pass through gives a candidate, and no
  walk finds a section. Deciding that sooner needs a bound of the two
  faces' distance above the tolerance, which the parametric intersection
  does not have.
- *The edge/face step, 0.9 to 1.1 s:* the 176 helix pairs above.
- *MakeBlocks, 1.3 to 2.0 s:* the middle check of the 652 pave blocks
  (0.5 to 0.6 s), on one thread: their ranges come from the vertices the
  loop puts on the curves, so they are not known before it; and the
  checks made again where a pair's inputs had changed (0.2 to 0.3 s in
  the runs timed step by step, which counted an edge as raised whenever
  its tolerance was updated; it now counts only where the tolerance
  changed).
- *The steps before and after,* 0.6 to 0.9 s in all.

## The plate's widened edges: which item leaves them (mitcad#5280)

The probe of bundle-dev-1082 (`cli.f3d_compare_booleans_probe`) on
5ef2dbd5's final plate: the intersection stopped after 33.2 s, 32.2 s of
it in the edge/face stage. With the fuzzy value 0.03 mm, above the
plate's deviation, it stopped as well (30.6 s in that stage). The
replay's plate has vertices of up to 0.168 mm tolerance and edges of up to
0.0837 mm; the file's has 0.00703 mm.

- The vertices over 0.1 mm lie at x = ±0.6263
  (y -24.1 to -9.0, z 180.7 to 198.8). The three edges of 0.0837 mm are
  B-splines 2.9 to 3.3 mm long at x = ±0.555 in the same stretch. That is
  where the rim's tangent chain is rounded with 1 (#88). Port patch 4679
  makes the four long pieces of that rounding tori and leaves its three
  short pieces walked, "their junctions with the tori within the walk's
  own tolerance". Its three walked pieces and the three widened edges
  match. That is a lead, not a finding: no figure so far ties the edges
  to an item.
- The slowest edge/face pairs are not those edges. The slowest, 13.8 s, is
  an edge of tolerance 0 (a B-spline 13.1 mm long at x = 0.25,
  y = -24.0, z = 173.0) against a B-spline face of the file's plate of
  2.67 mm2 beside it. The next is 4.0 s: a 5.3 mm edge against a face of
  0.66 mm2 at y = -17.2, z = 148.1. This is the same pattern as
  mitcad#5686's helix pairs: an edge that runs along a face of the other
  body, never within the tolerance and never far from it, which the
  edge/face intersector searches piece by piece.

The probe's earlier output had no tolerance by item. Now:

- The import's trace line of an item's change by its changed faces
  (`… by the faces each changed, … mm³ against the file's …`) also gives
  the widest edge the item's change added and the file's
  (`; the widest edge it added 0.0837 mm, the file's 0.0070 mm`, NaN
  where the kernel does not tell). The import already measured the item's
  for the check that an item's faces close (`closes_within`,
  mitcad#4837), but traced it only when a verdict on its faces came out on
  the state. The file's widest edge is measured with the same call
  (`changed_volume_and_widest_edge`) in place of `changed_volume`. The
  volume and slack are the same, so nothing is decided differently.
- `cli.f3d_compare_booleans_probe` prints those lines for the items
  adding an edge of 0.001 mm or more, with the item's number (the row's
  `#N`), and names the first item adding an edge wider than the import's
  geometric tolerance (0.01 mm).
- The probe's slow edge/face pairs also give how far the edge lies from the
  face's surface (the nearest and farthest of 11 points along it). The
  intersector's minimal distance is printed as `none` where it measured
  none; before, the largest double was printed in full.

The next bundle's figures decide the fix:

- If the first item wider than 0.01 mm is #88 at the widened edges, its
  walked pieces' junctions with the tori go to port patch 4679, within the
  import's tolerance.
- If the slow pairs' edges lie at about the plate's 0.0257 mm from the
  faces they run along, the stage's time is the two bodies' deviation and
  not the tolerances. The deviation comes from #37's corner and #38's end
  (the row's notes, mitcad#4997 and mitcad#5097).

## The nut's rounding beside a thread at the kernel's time limit (mitcad#4855, fourth round)

From bundle-dev-1072 on, `cli.chamfer_remnants_reported` and
`cli.chamfer_end_wall_reported` took 371 to 423 s on the nodes. Before,
they took 86 to 137 s.

The check history narrows it to one change:

- bundle-dev-1061 carried port patch 5452's OCCT change and stayed at
  96 s.
- bundle-dev-1075 carried mitcad#5284 without mitcad#5447 and took 381 s.

So the cause is mitcad#5284: in a try past the narrow faces, the body's
material the walls leave apart goes with the walls.

Both tests' steps.log show the same thing: Fillet5 (F150) takes
300.0 s, the kernel's default time limit (`DEFAULT_TIME_LIMIT`,
`core/model-base/src/abandon.rs`). F150 rounds the edges between a
revolved cut's face and a modelled thread's flank:

1. The kernel's rounding at the defaults fails in 0.2 s.
2. Try 1 past the narrow faces (no walls) finds no space past the far
   edges in 1.4 s.
3. Nothing else is traced until the limit.

Try 2 (walls) takes the thread's next turns near the flank away as
walls. On 17.12.2026 that try ended in 4.8 s, because the body filled
was not one valid solid, and the rounding was then built over the
cut-outs in 2.9 s. Since mitcad#5284, the pieces of that body that hold
no selected edge go back with the walls. The kernel's rounding on the
rest then never returns: no try line inside try 2 ends.

mitcad#5284's rule rests on two things its case has (a base going on
below the box the rim is looked for in, far below the band's edges):

- the piece lies past that box;
- the dressup does not reach the piece, so putting it back as it stood
  takes nothing back.

fill_overflow now checks both. Each piece apart goes with the walls only
where it reaches past the box of a wall it touches, and lies farther than
`contact` from the selected edges. Otherwise the try is refused as
before. The try's trace line now says how many pieces lay apart and
which check refused them. Where the pieces go with the walls, a line
says so before the dressup on the rest is built. `slow-steps.cmake`
prints these lines whatever their time, so the next bundle check's
steps.log shows which way F150's try 2 went.

`cli.chamfer_rim_on_deeper_base` (mitcad#5284's own case) keeps its
expectations: its base below the box's floor lies 8 mm from the band's
edges, and the bevel reaches 0.5 mm.

## The plate's boolean differences in the OCCT lab: no setting gives a result (mitcad#5280)

The probe's last output, kept in a check worktree's build folder
(`tools/cli/f3d-compare-booleans-probe/` of the build, overwritten by each
check): the final plate dumped with the stored one (229 faces each, the
replay's deviation 0.0155 mm, the file's 0.0216 mm, the comparison 27.8 s).
The two bodies were run in the OCCT lab: OCCT's pave filler on them alone,
step by step, as the comparison runs it (non-destructive, one thread). A
is the replay's plate, b the file's.

| fuzzy value | edge/face | face/face | intersection | a - b | b - a |
|---|---|---|---|---|---|
| 0.0001 mm (the comparison's) | 29.2 s | 8.3 s | 39.9 s | 0, invalid | 7961.2 mm³, invalid |
| 0.01 mm (the import's tolerance) | 5.0 s | 10.6 s | 17.3 s | 7963.9 mm³, invalid | 7963.5 mm³, invalid |
| 0.01 mm, glued (shifted) | 7.4 s | 0.002 s | 9.9 s | 7962.7 mm³, invalid | 7962.5 mm³, invalid |
| 0.05 mm (above the whole deviation) | 49.1 s | 16.0 s | 67.3 s | 7962.8 mm³, invalid | 7962.6 mm³, invalid |
| 0.05 mm, glued (shifted) | 71.0 s | 0.002 s | 73.0 s | 7962.7 mm³, invalid | 7962.6 mm³, invalid |

"Invalid": the shape checker finds faulty sub-shapes (self-intersecting
wires, a shell that cannot be oriented, faces not connected). A cut that
keeps the whole body's volume (7962 mm³) is no difference at all. The
comparison's plausibility check rejects all of them
(`plausible_differences`: their sum is far over four times the deviation
times the area). So these two bodies' boolean differences give nothing,
at any time and at any fuzzy value tried. Booleans that finish sooner
would only reach that same "not known" sooner. A larger fuzzy value
makes the edge/face step slower.

Where the 0.0001 mm intersection's time goes:

- **Four edge/face pairs take 21 s of the 29 s.** Each is a piece of a
  B-spline edge of the replay's plate (x = ±0.39 to ±0.44, y = -24.0 to
  -24.3, z = 172 to 177; tolerance 0.00004 mm) against a B-spline face
  of the file's plate beside it. The edge lies a few micrometres from the
  face, over the intersector's criterion (0.00024 to 0.00025 mm). So the
  quick coincidence check fails, and `IntTools_BeanFaceIntersector` takes
  its localized route (`ComputeLocalized`). Its boxes of the edge's pieces
  and the face's patches meet at every depth. It ends with 50 000 to
  68 000 pairs of an edge piece and a surface patch, and runs the curve
  and surface extrema on 43 000 to 51 000 of them (4.3 to 6.2 s a pair).
- **The probe's slowest pairs are not the filler's.** The probe runs its
  edge/face pairs without the quick coincidence check, which the filler
  uses where both of the edge's vertices lie on the face. The probe's
  slowest pair, the 13.1 mm edge at x = 0.25 against the 2.67 mm² face
  (10.6 s in the probe), takes 0.02 s in the filler.
- **The widened edges of the replay's plate are not among the slow
  pairs.** Its 0.0837 mm edges and 0.168 mm vertices (x = ±0.5 to ±0.63,
  z 180 to 199) cost nothing measurable. The import's trace names the item
  that adds them: Fillet25 (the trace's item 92, the row's #91, the
  rounding of the plate's side outlines). Its main faces lie on the
  file's within 0.01 mm. Only 4 of its corner faces (2.2 % of its new
  area) lie up to 0.044 mm off. (The probe calls the trace's item N
  "#N". The row's numbers are one lower: the trace's item 38 is the
  row's #37.)

Why the booleans run at all: the comparison leaves them out when every
point is measured and none lies over `BOOLEANS_ABOVE` (0.01 mm) from the
other body. The plate's largest distance, 0.0216 mm at x = -6.19,
y = 20.00, z = 162.67, lies in the box of a corner face of Fillet13 (the
trace's item 40, the row's #39). It is a B-spline face of 0.374 mm², and
the import's check of that item gives it as 0.0167 mm off the file's. The
bodies before the item lie 0.0018 mm (the replay's) and 0.0022 mm (the
file's state) from that point, so #39 is the first item that departs
there. #37's corner (mitcad#4997, its patch now in dev) agrees within
0.01 mm in the same import. Fillet12 (the row's #38) differs only in a
sliver of the file's (0.0024 mm², 0.020 mm), and a sliver gives the
surface deviation no points (mitcad#5097).

So the plate's time after the replay is set by its booleans, and these
booleans cannot give a result. Two ways remain:

- #39's corner face built on the file's within 0.01 mm (and nothing else
  of the plate over it). Then the existing rule leaves the booleans out,
  and the plate's comparison takes its points' time (about 1.5 s).
- Or the owner decides that the final comparison leaves out booleans
  where they cannot tell more than the points. Skipping them is a
  substitute, so it needs the owner's word.

The trace's cuts of the plate (`kernel.boolean` Cut, exact, 4 s a body)
are the same booleans and stop at their limit. The failure "the cut leaves
nothing of a body that the tool does not enclose" was a cut of
near-coincident bodies that correctly left nothing. Since c95c77e841
(`lies_within` to `kCutAwayReach`, the import's 0.01 mm) such a cut takes
its target as cut away.

## Whole thread faces measured after mitcad#5491 (mitcad#5855)

mitcad#5491's checks (above, "Whole thread faces checked again after
their thread") measured in the bundle checks that hold them: the kept
traces of bundle-dev-1164 (slot check-a) and bundle-dev-1165 (slot
check-b), `3282222f.trace` with whole faces and `3282222f.probe.trace`
with a face a turn (`MITCAD_THREAD_WHOLE=0`). No run was made for this.
The item times are the reports' `seconds`, the steps the traces' lines.

| Item, step | whole faces (1164 / 1165) | a face a turn (1164 / 1165) | before mitcad#5491, whole (1060 / 1062) |
|---|---|---|---|
| Hole5, translated | 0.31 / 0.33 s | 0.36 / 0.36 s | 0.33 / 0.41 s |
| Hole5, its thread (`thread-trace: F11`) | 0.63 / 0.60 s | 0.67 / 0.54 s | 1.12 / 1.08 s |
| Hole5, item | 1.06 / 1.04 s | 1.05 / 1.02 s | 1.20 / 1.30 s |
| Hole6, translated | 1.09 / 0.99 s | 1.09 / 1.07 s | 3.49 / 3.41 s |
| Hole6, its thread (`thread-trace: F13`) | 0.74 / 0.72 s | 0.60 / 0.63 s | 1.41 / 0.91 s |
| Hole6, definition evaluated ahead | 0.84 / 0.81 s | 0.62 / 0.64 s | 0.84 / 0.84 s |
| Hole6, item | 1.89 / 1.79 s | 1.77 / 1.79 s | 3.39 / 3.10 s |
| C-Pattern6 (#20), the features' changes found | 1.51 / 1.55 s | 1.87 / 1.84 s | 3.21 / 2.77 s |
| C-Pattern6, the copies united | 0.41 / 0.36 s | 0.64 / 0.62 s | 2.24 / 1.80 s |
| C-Pattern6, the cut | 0.70 / 0.77 s | 1.37 / 1.40 s | 2.47 / 2.13 s |
| C-Pattern6, item | 3.39 / 3.39 s | 4.15 / 4.01 s | 7.18 / 6.61 s |

Hole6 is now 7 % and 0 % over its time with a face a turn, and its
inputs are read as fast with whole faces as with a face a turn: the two
cuts of the hole on its own no longer check Hole5's whole crest again.
C-Pattern6 is now faster with whole faces than with a face a turn, in
each of its three steps: fewer, larger faces to clip, unite and cut, and
no step checks the whole crests again. The 0.1-0.2 s Hole6 still spends
more in its thread and its evaluation is the whole faces' join itself
(`whole=78->25` in its thread's trace line), not a check repeated.

| Wanted (mitcad#5855) | achieved / target | gap and cause |
|---|---|---|
| Hole6 and #20 read from a bundle check holding mitcad#5491 | 2 / 2 | bundle-dev-1164 and 1165 |
| the numbers in the row's comment | 1 / 1 | `tools/cli/f3d-designs/3282222f.txt` |
| Hole6 and #20 within about 10 % of a face a turn | 2 / 2 | nothing to cut: neither is more than 10 % over |

## The copies' components evaluated side by side while the import fills them (mitcad#5920)

`cli.f3d_relationship_slides_inside_copy` (one design, ten linked
documents, 62 items) took 287.6 to 351.8 s of the wall clock in the dev
bundle checks of 21.12.2026 (bundle-dev-1159 to 1171), 841.8 to 922.1 s of
processor time. The trace the test keeps since mitcad#5868 (the check of
bundle-dev-1168, where it took 287.6 s; the import's clock ends at 268 s):

| Part of the import | trace clock | seconds |
|---|---|---|
| the linked documents' own imports, side by side | 0 to 50.9 | 51 |
| the inserted sub-assembly's own import (its fill 33.2 s) | 50.9 to 87.6 | 37 |
| the design's fill: the sub-assembly's two arrangements | 87.9 to 176.8 | 89 |
| the design's fill: the wheel assembly (its four bearings' roundings) | 186.0 to 218.5 | 33 |
| the design's fill: the other documents | 176.8 to 186.0 | 9 |
| the occurrences inside placed (one recompute) | 218.6 to 235.9 | 17 |
| the design's 62 items (the captured positions 1 to 5 s each) | 236.5 to 268.0 | 32 |

So the fill of the components of other documents took 149 s of 268, and
every second of it is the copies' recomputes: each copy evaluates every
feature of its document again (an offset of 8 of 88 faces of a ball
retainer 5.5 to 6.5 s, six times in the fills; the wheel assembly's 33 s
mostly a bearing's roundings on B-spline faces, in each of four copies),
on the import's thread alone, while the
linked documents' own imports before them had used several threads. The
results of a feature are named by its uid, so a copy could not take its
source's results (above, mitcad#4857; since mitcad#6081 it takes them
under its own names, [below](#a-copy-takes-the-results-of-its-document-mitcad6081)),
and the repeated evaluations the test counts (286, 154 of them kept by the positions inside) are what the
test checks, so neither is what changes here.

**Now** the fills evaluate the copies' components on the recompute's
workers (mitcad#842, `core/model/src/recompute/ahead.rs`;
`Importer::fill_references`, `prefill.rs`): the features of independent
components run side by side, each component's in order on a worker with
a kernel of its own, and the recompute takes their results in timeline
order where it would take a cached one, so the design, its uids, names,
statuses and the cache are those of one thread. A feature that reads
another component (a ball retainer's sketch on its bearing, and so the
offset after it) is still evaluated by the recompute in order. The
threads come from the import's budget (`Progress::helper`: its
`--threads`, shared with the work beside the replay, none while the
process uses half of its memory limit or more), are held while the
fills, the copies made inside copies and the placing of the occurrences
inside run, and are given back before the first item; without a progress
the import's `threads` are used. The design's own items and their
definitions evaluated ahead (mitcad#95) are as before.

The trace now says where a fill's time goes: "the copies' features
evaluated on up to N threads" once, and after each copy, after the copies
made inside copies and after the occurrences inside are placed, how many
features the recompute evaluated, their evaluations' time in all and the
five longest of 0.5 s or more with their components
(`prefill::evaluated`). The test prints those of 5 s or more
("slow fill: …"). With several threads the time in all is the sum of the
workers' evaluations, more than the wall clock between the lines.

Tests: `core.import` (`fill_workers_5920_tests`: a part of two
components with a block each, placed in an assembly, imported with one
thread and with four: with four the blocks are extruded on the recompute's
workers, and the two designs have the same features with the same uids,
names and components and the same bodies; the document's recomputes after
the import use one thread again); `cli.import_f3d_references_threads`
compares a package imported with four threads and with one as before,
now with the fills on workers. The time of
`cli.f3d_relationship_slides_inside_copy` is read from the bundle check
that carries this; its expectations are unchanged.
What was left of its time after this, and what changed then:
[Second arrangements and the placing inside](#second-arrangements-take-the-first-ones-results-mitcad5920).

## A large package's time limit, retries and memory (mitcad#5892)

A reported `.f3z` assembly (439 MB, 34 files, 18 designs replayed with
8,059 timeline items between them, a root design of 307 MB) did not
import in three runs: with `--hang-limit 90 --time-limit 900` it ended
after 8,158 s with the error that the import hung in the geometry kernel
and nothing saved; with `--threads 2 --time-limit 300` under a cgroup of
20 GB (4 GB swap) it stood at about 9.5 GB for 1.5 hours and then grew
until the cgroup's out-of-memory killer ended it at 20.9 GB; in the
application (File > Open and Import, no cap, 30 GB of memory and 16 GB
of swap) the desktop stopped responding and the system's out-of-memory
killer ended the import after about 115 minutes at 21.4 GB.

What the code did, and what it does now:

- **The time limit started again** for every replay: each document's
  import and each of up to nine tries of the watchdog counted the whole
  limit from its own start (`Importer::start`); nine tries of 900 s
  each fit the 8,158 s of the first run (the trace was not taken). Now the limit is one deadline
  (`mitcad_import::ImportDeadline`, `TimelineOptions::deadline`) set when
  the import of the design opened starts and shared by its tries and the
  documents it refers to (see *Time limit* above). A try run again after
  it says so in the report.
- **A hang before the first item** brought the stored bodies in without
  the timeline, which for an assembly whose bodies are all in other
  documents is an empty design (an error). Once the time limit is over
  the timeline runs once more first, every modelling item taking its
  state, which keeps the components and the documents' fills.
- **A try that does not end** after the hang limit used to have the next
  try started beside it whatever the memory. It now waits for room
  (below 70 % of the tightest limit) up to the hang limit again, and at
  85 % ends the import with an error that leaves the document opened as
  it was; under an address-space or data limit (`ulimit -v`, `ulimit -d`)
  it counts resident memory only, so the smaller stacks of mitcad#58 still
  start the next try
  (`room_beside_abandoned`, `core/ffi-imports/src/f3d_import.rs`).
- **Documents imported side by side** (as many as `threads`; eight in
  the application) each read their file's bodies and replay beside the
  others: from 70 % of memory on, the next document waits for one to end
  (`wait_for_room`, `core/ffi-imports/src/f3d_references.rs`).
- **Swap counted as memory left**: the guard measured against the memory
  the system had left with its free swap, so it could let the
  application's import grow into 16 GB of swap before it gave anything up. The `.f3d` import's guard now also
  measures against the memory left without swap
  (`MemoryUse::within_physical_memory`, Linux).
- **The trace** (`MITCAD_IMPORT_TRACE`) names each phase of each design
  with the memory as the guard measures it, the tries and kernel calls
  given up that still run and the time left of the limit: reading the
  file, the documents it refers to (and a document waiting for memory),
  each try's start, end or hang, every 30 s where a try is and how often
  memory ran low, and `mitcad-cli`'s save ("import: [12.34] Package.f3z:
  try 2 starts; memory 9.5 GiB of 20.0 GiB (…) (47 %), 1 given up still
  running, 0.0 s of the time limit left").

Tests: `cli.import_f3d_package_time_limit_retry` (the synthetic linked
package, first try stalled, limit over: report, trace, saved design
reopened and the same as a plain import); `core.f3d_import`'s
`test_watchdog_before_replay` (the linked-only root still fails without
touching the document under memory pressure and an expired limit, and
is recovered with the first try stalled only) and `test_out_of_memory`
(memory, time and a forced retry at once); `core.import`'s
`after_the_time_limit_items_take_their_states` (low memory and the time
over at once); `mitcad_import_base`'s deadline and memory tests.

Not measured yet: the reported package is not stored with the reported
files (it was linked from an outside service), so which phase held the
memory that grew past 9.5 GB is not known. The trace above is what the
measurement needs; with the package stored, its run under the reported
cap is

```sh
systemd-run --user --scope -p MemoryMax=20G -p MemorySwapMax=4G \
  env MITCAD_IMPORT_TRACE=1 mitcad-cli import-f3d <package>.f3z \
  --save out.mitcad --references <empty folder> --accept-deviations all \
  --threads 2 --hang-limit 90 --time-limit 300 2> trace.txt
```

and the same with `--time-limit 900` and the default threads.

## The documents of a package kept only for their copies (mitcad#5976)

The reported package of mitcad#5892 (now stored with the reported files,
`mitcad-reported/cloud-2279/`) stood at about 9.5 GB while the documents
it refers to were imported and then grew past its 20 GB cap once its
design's own replay began. What the code held there, read from the code
(the package's run under the cap is still to be measured, see below):

- **Every document's whole evaluated history.** Each document the design
  refers to is imported into a model document of its own
  (`import_reference`, `core/ffi-imports/src/f3d_references.rs`), kept in the
  import's reference cache and, for the documents of the design opened, in
  its `References` to the end of the import, its tries included. Such a
  document kept what a design open for editing keeps: each feature's
  result (the bodies after every feature, its sketches and datums), the
  cached results of every definition the import tried, and the results of
  the documents copied into it in turn. Nothing read them again: the
  design's components are filled by copying each document's definition
  (`Document::fill_component_copy`, `DocState::copy_component_mapped`),
  and the copies evaluated every feature again under their own uids
  (mitcad#5920; until mitcad#6081); the fills and the captured positions read only the
  document's assembly, the placements of its last recompute and its light
  bulbs. So each document's evaluated history stayed beside the copies'
  through the design's replay (a sub-assembly's twice: in its own document
  and in the copy of it), the memory a replay of all the package's
  documents takes held twice over while the design's own items ran.
- **Now** each document keeps only what its copies read once it is
  imported: `Document::keep_for_copies` (`core/model`) drops its cached
  results, its preview and the results held for a rolled-back sketch edit,
  and keeps its definition, assembly, light bulbs and placements; the
  import then gives the freed memory back to the system
  (`release_free_memory`). Its features' own results were dropped too;
  since mitcad#6081 the copies take them ([below](#a-copy-takes-the-results-of-its-document-mitcad6081)),
  so they stay unless the memory is tight. The trace says it per document
  ("Packaged part: kept for the copies of it: the results of <k> features;
  <n> other evaluated results (<m> MiB) released; memory …"), so a run
  under a cap shows what each document held. The documents' reports (items, fallbacks, bodies, light bulbs) are
  taken from their imports before, and the design's copies, fills and
  placements are the same (`core.model`'s
  `a_design_kept_for_its_copies_drops_its_geometry_and_copies_the_same`:
  a copy made from the document kept for its copies is the copy made
  before; `cli.import_f3d_package_references_kept_for_copies`: the
  synthetic package's documents both released, linked and their bodies
  placed as before).

Still to be measured on the reported package (the runs of mitcad#5892,
with `MITCAD_IMPORT_TRACE=1`; the trace's lines give each phase's memory,
the documents' releases, each try's start, end or hang and the save):

```sh
systemd-run --user --scope -p MemoryMax=20G -p MemorySwapMax=4G \
  env MITCAD_IMPORT_TRACE=1 mitcad-cli import-f3d <package>.f3z \
  --save out.mitcad --references <empty folder> --accept-deviations all \
  --threads 2 --hang-limit 90 --time-limit 300 2> trace-2.txt
env MITCAD_IMPORT_TRACE=1 mitcad-cli import-f3d <package>.f3z \
  --save out-900.mitcad --references <empty folder> --accept-deviations all \
  --hang-limit 90 --time-limit 900 2> trace-900.txt
```

and the application's File > Open and Import on the package on a hidden
display under the same cap. What else holds memory in the design's own
replay, which these runs will show by phase: the design's file read and
its bodies converted before the documents are imported (`prepare`, held
by every try), the copies' own evaluated histories in the design (each
arrangement of a document a copy of its own where the captured positions
place its occurrences differently, mitcad#4905), and the history states
the replay builds from the file.

## The thread's sizing definitions at their share (mitcad#5946)

63715f45's second thread (#9) fell back in four bundle checks
(bundle-dev-1126, 1134, 1169, 1181) and came in parametric in the others:
its sizing definitions 2 and 3 (an offset of the cylinder face, -0.972 mm,
then the thread; definition 2 one more offset of the cone beside it,
-0.619 mm, between them) ran out of their 6 s (`SIZING_OFFSET_SECONDS`).
Read from the kept traces of one check slot, no run made for this: the
failing run of bundle-dev-1181 and the passing run of the next check
there. The offsets are wall-clock times of the offset trace, the
definitions the import's own clock.

| Step of definitions 2 and 3 | passing run | failing run (bundle-dev-1181) | arcs a face a turn (bundle-dev-1066) |
|---|---|---|---|
| the kernel's offset of the body (31 faces) | 2.42 / 2.44 s, built, not a valid solid | 2.84 / 2.93 s, the same | failed after 1.58 to 1.90 s |
| of it: intersecting the offset faces again after the loops | 0.81 / 0.83 s | 0.83 / 0.99 s | |
| of it: intersecting the edges on the faces (2D) | 0.77 / 0.78 s | 0.91 / 0.96 s | |
| of it: intersecting neighbouring offset faces | 0.47 / 0.48 s | 0.54 / 0.74 s | |
| of it: the unique intersection | 0.27 s | 0.30 / 0.35 s | |
| the regions the faces enclose (built) | 2.09 / 2.10 s | 2.43 / 3.07 s | 0.87 to 0.98 s |
| definition 3's thread | 1.35 s | cut off after 0.52 s | |
| definition 2's second offset | stopped after 2.01 s | stopped after 1.32 s | |
| definition 3 | 5.74 s | 6.00 s, cut off | |
| definition 2 | 6.00 s, cut off | 6.00 s, cut off | |
| the item | parametric in 8.48 s | fallback in 7.98 s | |

What that tells:

- **The offset is not where the runs part.** The kernel's offset ends in
  2.4 to 2.9 s, as the OCCT lab's run with port patch 5517 did (2.9 s), and
  its steps are those the lab timed. No step of it is slower than in the
  lab. Its end differs: the lab's input, read back from a text dump, failed
  in `BRepOffset_Inter2d::ExtentEdge`; MitCad's own offset builds a shape,
  and the check rejects it (a face that cannot be oriented, its wire not
  closed). Then the regions the faces enclose move the face: the shape
  that is checked against the file, within 0.01 mm.
- **The share is the three steps together.** Definition 3 is the offset
  that fails, the regions after it and the thread: 5.7 to 6.5 s of a 6 s
  share. So a few tenths of a second of the node decide whether #9 comes
  in. Definition 2 has a second offset and its regions on top, and never
  ends within its share.
- **The regions now take two to three times as long.** With the arcs a
  face a turn they took 0.9 s, with them joined over all the turns 2.1 to
  3.1 s. The faces they move and the walls around them are the same
  (the cylinder, the cone and the plane, far from the thread). What
  changed is the body they are measured against and joined with: each
  region bounded by the moved face is cut with the whole body to measure
  its share inside it, and the regions are taken out of the body and put in
  by boolean operations, the joined thread faces among its faces.

Changed, so that the next bundle check says which of those steps it is:

- `move_through_region` writes its steps with the import's trace (one line
  `the regions the faces enclose, step by step: built in … s; its steps:
  …`, also when it fails): the surfaces continued, the space divided by the
  faces as they are, the regions measured inside the body (with their
  count, a boolean operation with the body each), the cells of the
  continued surfaces told apart, the regions at the new place, the body
  changed by the regions (with the count of boolean operations), the naming
  and the check.
- 63715f45's row has a probe again (`MITCAD_OFFSET_DUMP=f3d-designs`): the
  bundle check prints both runs' times item by item, passing or not, and
  the probe writes each offset's exact input, in the binary format too,
  for the OCCT lab. `item_time_lines` (`tools/cli/f3d-designs.cmake`) now
  also prints each offset way's end (built or failed, its seconds), the
  kernel offset's end with its longest steps, and the regions' steps line.
  (The checks of 23.12.2026 showed definitions 2 and 3 in 1.5 to 3.0 s of
  their 6 s: the row has no probe any more.)

| Wanted (mitcad#5946) | achieved / target | gap and cause |
|---|---|---|
| where definitions 2 and 3 spend their 6 s, from the failing run | 1 / 1 | the table above: the offset that fails, the regions, the thread |
| the definitions' times in a passing run's log | 1 / 1 | the row's probe, from the next bundle check on |
| the first step of the kernel's offset that differs from the lab's 2.9 s | 1 / 1 | none is slower; the offset differs in its end (a shape that is not valid), and the time lost is in the regions after it |
| the offset ending well inside the share | 1 / 1 for the offset (2.4 to 2.9 s of 6 s), 0 / 1 for the definition | the definition's share also holds the regions (2.1 to 3.1 s) and the thread (1.3 s) |
| Thread3 parametric in every run, definitions 2 and 3 under 4 s | 0 / 1 | needs the regions' slow step (the next check's line) made quick, or the kernel's offset of this body valid (the regions not needed: about 3.7 to 4.2 s, still not under 4 s); the exact input for the lab comes from the probe |

## The history's bodies converted when asked for (mitcad#5976)

The second holder named above, read from the code (the package's runs
under its cap are still to be made, as above): reading a design converted
the bodies of every history state the replay asks for by the timeline
(each item's state and the state its operations start from) to the
neutral model (`StoredFile::link_bases`, `core/ffi-imports/src/f3d_import.rs`),
and each conversion stayed in the file's `StoredFile` to the end of the
import (`Variant::body`, once set never released). The `StoredFile` is
read before the documents the design refers to are imported and is
shared by every try, so a package's design of 307 MB (most of the
reported package) held the neutral model of every state's bodies through
the hours of those imports and its own replay; the replay's release of
the states behind it (mitcad#885, `release_before`) dropped only the
shapes built from them.

Now:

- **While reading**, only the bodies of the states the replay asks for
  first (`first_asked`, the states its first item builds ahead) are
  converted, as before with the large ones healed meanwhile
  (mitcad#676). The others are converted when the replay asks for them
  (mostly on the threads that build the history's bodies ahead,
  mitcad#103). Whether one is large enough to reuse healed faces is told
  from its first faces, as for any body not converted (mitcad#675).
- **Behind the replay**, `release_before` also drops the conversions of
  the bodies no state from the replay's on has
  (`StoredFile::release_converted`). A body asked for again (a retry
  from the state before an item, a try run again from the start) is
  converted again from the history, which gives the same body. The
  bodies of blobs without a history (the stored design's) stay: they
  cannot be converted again and are asked for to the end. A try still
  using a body (one the watchdog gave up that still runs) keeps its own
  reference to it, and a body being converted is left as it is.
- **The trace** (`MITCAD_IMPORT_TRACE`) says how many distinct bodies
  were converted while reading ("import: 7 of 40 distinct bodies
  converted while reading") and each release ("import: 3 converted
  bodies of the history states before state 12 released").

The geometry is unchanged: the bodies are converted from the same
history state as before, only later. The time moves from reading to the
replay's builds ahead.

Test: `cli.f3d_converted_bodies_released` (the reported design of
report #1997 under `MITCAD_MITCAD_REPORTED`, 27 history states, imported
with the trace on: fewer bodies converted while reading than there are,
conversions released behind the replay, every stored body matched by
volume, no item falling back; its row in `tools/cli/f3d-designs/`
checks its items one by one).

## The nut's rounding beside a thread, fifth round (mitcad#5988)

Three tests of the nut design jumped about fourfold in bundle-dev-1064-r2
and have stayed there: `cli.chamfer_remnants_reported` (114 to 398 s),
`cli.chamfer_end_wall_reported` (103 to 395 s) and
`cli.dressup_blend_remnants_reported` (94 to 379 s). publish-dev-1064
brought them to dev. The bundles 1065 to 1071 without its branches stayed
fast.

The three tests' steps.log of bundle-dev-1194 still show the same thing,
after the fourth round's narrowing above:

- Fillet5 (F150) takes 300.0 s, the kernel's time limit, in each test.
- Its try 2 past the narrow faces (walls) fills the body in 5 to 9 s.
- One piece of that body apart from the selected edges' piece goes back
  with the walls. This is mitcad#5284's rule, from fix-5284 in
  publish-dev-1064.
- The rounding on the rest never returns.

So the piece passed both of the fourth round's checks: it reaches past
its wall's box, and it lies beyond the rounding's reach. No other feature
of the three designs grew. That one call is three quarters of each test's
time, and F150 itself fails at the limit, where it was built in about 3 s
before.

mitcad#5284's case is a base going on below the box a rim is looked for
in. There, the plane of the band's bottom strip (the narrow face the rim
rises from) parts the two pieces:

- the band, which holds the selected edges, lies wholly on the strip's
  material side;
- the base's part below the box's floor lies wholly past the strip's
  surface, on the rim's side.

`fill_overflow` now puts a piece apart back only where that holds for a
wall the piece touches and reaches past the box of. The face must be a
plane, and both pieces' bounding boxes must lie on their sides of it,
within the tolerance (`plane_parts`, `geometry/src/cutouts.cpp`).
Otherwise the try is refused as before mitcad#5284. Its trace line ends
with "one not parted from it by the plane of the face its wall rises
from". It never holds where the face is not a plane, such as a thread's
helical flank. The bundle check's steps.log shows which way F150's try 2
goes now. `cli.chamfer_remnants_reported` now also expects F150 to be
built. Its status is a warning for a repaired edge reference: an edge of
its selection is found as another piece of the thread's flank after a
change in Thread3.

In bundle-dev-1196, F150 was built over the cut-outs in 18 s. The three
tests took 137 s (chamfer remnants), 136 s (chamfer end wall) and 117 s
(dressup blend remnants).
`cli.chamfer_rim_on_deeper_base` and the 547b68ad design row are
mitcad#5284's own cases and keep their expectations.

### The regions' slow step: the side of the material by a classifier of the whole body (second round)

The step lines of the regions the faces enclose came with bundle-dev-1194's
check (the design's row and its probe, in both check slots; no run made for
this round). In each of the four runs that had them, one step took most of
the regions' time:

| Run (bundle-dev-1194's checks) | the regions, built | the surfaces continued (3 surfaces) | the body changed by the regions (2 boolean operations) | the other six steps | Thread3 |
|---|---|---|---|---|---|
| slot a, the row's run | 2.42 / 2.73 s | 1.84 / 2.12 s | 0.44 / 0.50 s | 0.14 / 0.12 s | fallback in 7.91 s |
| slot a, the probe's run | 2.21 / 2.55 s | 1.69 / 2.00 s | 0.39 / 0.43 s | 0.13 / 0.12 s | parametric in 8.33 s |
| slot b, the probe's run | 2.03 / 1.96 s | 1.55 / 1.45 s | 0.37 / 0.40 s | 0.11 / 0.11 s | fallback in 7.99 s |

The step "the surfaces continued" does more than continue three surfaces (a
cylinder, a cone and a plane, which take milliseconds): it also reads, for
the moved face and for each face around it, which side of it the body's
material lies on (`Side`, `move_through_region`, `geometry/src/replace.cpp`).
That reading (`outward_at`) classified two points a face, just off it on
either side, each by a `BRepClass3d_SolidClassifier` made for that point on
the whole body. Each such classifier makes an intersector for every face
of the body (sampling its surface), classifies a point at infinity and then
the point by a ray through the faces. Beside #4's thread, whose rounded
arcs and flanks run over all the turns as one face each, every classifier
works through those long B-spline faces again: six classifiers took 1.45 to
2.12 s, the three faces themselves a few milliseconds. With the arcs a face
a turn the same regions took 0.9 s in all.

The faces said it themselves: a face that bounds a solid on one side has
the material behind its outer normal, its surface's normal reversed where
the solid holds the face reversed (OCCT's orientation of a solid's faces,
which every valid solid keeps). So the regions now read each face's side
from how the body's solids hold it (`MaterialSides`): no classifier where
a solid holds the face one way. A face that no solid holds, or one held both
ways (inside a solid), is classified as before, by one classifier of the
body loaded once for all such faces. The point inside the face and the
normal there are the same as before; the side is the classifiers' answer
for every face of a valid solid. `geometry.move_faces_through_region` also
offsets its chamfer on the plate turned over (a location on the same
faces): the same volume change, so the side is read through the location.

Expected, from the times above (no run of this round): the regions 0.5 to
0.6 s instead of 2.0 to 2.7 s, so definition 3 (the offset that fails,
2.2 to 3.7 s; the regions; the thread, 1.3 s) about 4.0 to 5.6 s of its
6 s. Definition 2 offsets a second face (the cone) after the first, with
the kernel's offset of the body again (stopped after 1.3 to 2.0 s in the
failing runs) and its regions: about 6.5 to 9 s, still past its share. The
bundle checks show it: the row's probe prints both runs' step lines.

| Wanted (mitcad#5946, second round) | achieved / target | gap and cause |
|---|---|---|
| the regions' slow step found | 1 / 1 | the side of the material read by two classifiers of the whole body a face, 1.45 to 2.12 s of 1.96 to 2.73 s |
| that step made quick | 1 / 1 in the code | read from the faces' orientation in the body's solids; the times come from the next bundle check |
| definition 3 under 4 s | 0 / 1 expected (about 4.0 to 5.6 s) | the kernel's offset of the body (2.2 to 3.7 s, a shape that is not valid) and the thread (1.3 s) stay |
| definition 2 under 4 s | 0 / 1 | two kernel offsets of the whole body (each over 2 s) before the thread; needs the kernel's offset of this body quicker or valid (OCCT lab, the probe's binary input) |
| Thread3 parametric and verified in five consecutive bundle checks | 0 / 5 | waits for the bundle checks; definition 3 then has about 0.4 to 2 s to spare |

## A rounding whose ends run on smoothly is not ended on their planes (mitcad#5977)

A rounding of three edges in a core, with radius 10, gave way at its 20 s
share of the item's time in bundle checks. Its first definition took 17 to
28 s depending on the machine's load. Then only the retry on the file's
state built it, and the rounding after it started from the stored body and
fell back. The kernel builds the three edges in 0.46 s. The rest went to
`ended_where_run_past` (`geometry/src/dressup.cpp`), which takes a rounding
that ran on past a chain's end into the material beyond and builds it again
ended on the end face's plane: at reaches of 1.5, 2.2 and 3 contacts, 5 to
10 s each, and none of them gave a body to keep.

The first fix took the edges for closed rims, and the time stayed. The
rounding's input, written by the probe, shows what they are: three arcs of
35 degrees of one circle, where a cone meets a coaxial cylinder, each with
two ends. At each end the arc meets a flat strip 1.7 mm wide at a slant of
39 degrees, and the strip runs on without a crease into a round of radius 5
beside it. Such a strip is no wall to end a rounding on. The kernel's
rounding rolls on over it, and the file's body has the same (the check on
the file's state: their new faces on each other within 0.01 mm).

`end_planes` already left out ends whose face runs on smoothly, but only
where the edge is a line at right angles to the plane. Now
`ended_where_run_past` leaves them out for every edge
(`end_face_runs_on_smoothly`). In the kept traces of all the designs in the
corpus this rounding was the only one that ran past an end plane, and the
builds never gave a result, so the bodies stay as they were. Three tests of
a reported design with the same rounding spent 17 to 25 s there too
(`cli.chamfer_remnants_reported`, `cli.dressup_blend_remnants_reported`,
`cli.chamfer_end_wall_reported`).

A closed edge has no end in that search either: the search counted it as a
chain ending at its own vertex, at both of its ends.

Test: `geometry.fillet_end_face_runs_on_smoothly` (a slanted edge ending on
a strip that runs on into a hollow, the volume removed exact, no build
ended on a plane).

### The kernel's offset of the body in the OCCT lab (third round)

bundle-dev-1199's check had the second round. Its row and probe runs of
63715f45 (one check slot; no run made for this round) both came in
parametric:

| Step | the row's run | the probe's run |
|---|---|---|
| the kernel's offset of the body, definitions 2 and 3 (cylinder, -0.972 mm), failed | 2.71 / 2.84 s | 2.39 / 2.41 s |
| the regions, definitions 2 and 3, built | 0.58 / 0.82 s | 0.51 / 0.53 s |
| definition 3's thread | 1.40 s | 1.25 s |
| definition 2's second kernel offset (cone, -0.619 mm), failed | 2.29 s | 2.22 s |
| definition 2's second regions, built | 0.24 s | 0.27 s |
| definition 3 | 4.84 s | 4.09 s |
| definition 2 | 6.00 s, cut off | 6.18 s, cut off |
| Thread3 | parametric in 8.34 s | parametric in 8.55 s |

So the regions are no longer what decides: the kernel's offset that fails
is more than half of definition 3 and, twice, of definition 2.

The OCCT lab ran that offset on the probe's exact input of the row's run
(the binary dump; the chain with port patch 5517; one cylinder face moved
-0.972, Skin, tolerance 1e-6, sharp joins, every other face at 0), with
the kernel's steps timed and its faces followed, both inputs (the
cylinder's and the cone's offset) alike:

| The kernel's offset of the body (31 faces), in the lab | seconds or count |
|---|---|
| the whole offset, built, not valid | 2.54 / 2.60 s |
| the first connection of the offset faces (`BuildOffsetByInter`) | 0.82 to 0.90 s |
| the faces intersected again once built (`Intersection3D`) | 0.80 to 0.95 s |
| the edges intersected on the faces (`Intersection2D`) | 0.73 to 0.88 s |
| the rest (the faces' offsets, the loops, the shells, the solid) | about 0.1 s |
| the shape it builds | 23 faces of the 31: the thread's 7 faces and one of its end faces are missing |

**Where the time goes.** No step is slow by itself. Each of the three
parts goes through the same faces: the thread's two flat end faces
(planes) with the thread's joined faces, all at distance 0, far from the
moved face. About 14 such pairs are intersected in each round, 0.02 to
0.12 s each. Each round intersects them anew, first as enlarged faces,
then as built faces. Four of the joined faces then take 0.18 to 0.23 s
each to have their edges intersected in their parameters. The cylinder,
the cone and the plane round the moved face take a few milliseconds.

**The first step that goes wrong.** In `BuildOffsetByInter`, the loops of
the enlarged faces are built from their sections (`BRepOffset_MakeLoops::
Build`). Seven sections lie on the end plane at the thread's start. Two
of them get no vertex at all. Two others run along each other where a
narrow cylinder strip of the thread lies between them, and carry a
cluster of more than ten vertices within 0.15 mm. The loop round the
thread does not close, so that plane's offset comes out as a whole disc:
one wire of one edge, with the thread's opening closed. Five of the seven
thread faces get no loop at all. The thread's other end plane does the
same. The second round (`Intersection3D`, `Intersection2D`, the loops
again) cuts two thread faces into ten pieces each. The shells are then
one closed shell of 23 faces and 17 loose shells of one face each.
Keeping the closed shell drops the whole thread, and the check rejects
the shape: a face that cannot be oriented, its wire not closed. That is
the "invalid shape" in the trace.

**Why.** The thread's flank and arc faces meet each other tangentially,
and both end on the plane at sharp edges. Where such an edge pair meets,
the plane's sections with the two faces are tangent to each other, so
their intersection in the plane is ill-conditioned. The kernel has a way
for that meeting (mitcad#1199, `MeetAlongTangentEdge`): the vertex is
taken where each section crosses the offset of the tangential edge, on
the faces beyond. Here it does not give the vertices. All three faces at
such a vertex are at distance 0, so the vertex is the body's own vertex.
Each section is still the intersection of an enlarged joined face, 16 to
17 mm long, with the plane. Which condition of that way fails at these
vertices is not settled. With the arcs a face a turn the same offset
failed too (bundle-dev-1066, above), so joining the arcs did not cause
it.

**What it would take.** A face at distance 0 whose neighbours across an
edge are also at distance 0 keeps that edge: the section of two faces
that do not move is their own edge, with their own vertices. Only the
edges and vertices of faces next to a moved face need to be intersected.
The thread's loops would then close at the body's own vertices, and most
of the 2.5 s would not be spent at all. This is a change to the flow of
`BRepOffset_MakeOffset` (`BuildOffsetByInter`, `BRepOffset_Inter3d`,
`BRepOffset_Inter2d`). It touches every offset of a body, so it needs a
port patch of its own with the lab's offset groups and MitCad's offset
tests. It was not done in this round. A patch that only makes these
tangent meetings close would make the offset valid, but no quicker:
definition 3 would take 2.5 s plus the thread's 1.3 s, about 3.8 s, and
definition 2 would take two offsets plus the thread, about 6 s.

**What the share allows.** Both of definition 2's offsets run the
kernel's offset of the whole body. Definition 2 can be under 4 s only
where the kernel's offset of this body takes under about 0.9 s (failed,
with the regions after it) or under about 1.3 s (built). That is the
change above. Running the regions before the kernel's offset where the
faces round the moved ones are planes, cylinders or cones would also
bring definitions 2 and 3 to about 2.4 and 1.8 s. It would change which
way moves the faces in every design that offsets such faces on a body
with free-form faces elsewhere, so it is left to the owner. It was not
made.

The lab keeps the case as `5946-offset-beside-thread-ends` (the exact
input, RESULT lines: built, not valid, 23 faces), so a change of the
offset can be checked against it.

| Wanted (mitcad#5946, third round) | achieved / target | gap and cause |
|---|---|---|
| where the kernel's offset of #9's input spends its time | 1 / 1 | the thread's end planes with its joined faces at distance 0, intersected in three rounds (0.8 + 0.9 + 0.8 s), none slow by itself |
| the first step of the kernel's offset that differs from a valid offset | 1 / 1 | the loops of the enlarged end planes in `BuildOffsetByInter`: their sections with two tangent thread faces get no common vertex; the end plane comes out a disc, the thread's faces loose |
| the offset ending well inside the share, built or failed | 0 / 1 | needs the faces at distance 0 that touch no moved face kept as they are (a port patch on the offset's flow, not made) |
| definition 3 under 4 s | 0 / 1 (4.09 and 4.84 s in bundle-dev-1199) | the kernel's offset that fails (2.2 to 2.8 s), the regions (0.5 to 0.8 s), the thread (1.3 s) |
| definition 2 under 4 s | 0 / 1 (cut off at 6 s) | two kernel offsets of the whole body (2.2 to 2.8 s each) |
| Thread3 parametric and verified in five consecutive bundle checks | 1 / 5 (bundle-dev-1199) | definition 3 has 1.2 to 1.9 s to spare in those runs |

### Only the faces beside the moved ones are offset (fourth round)

OCCT port patch 5946 is the change the third round named: a face at
distance 0 that meets no moved face is kept as it is. Where only some faces
of a solid move, the kernel's offset now takes the moved faces and those
with an edge or a vertex on them, offsets them as an open shell and joins
them to the kept faces along the edges between the two. The thread's faces
and its end planes are no longer offset or intersected at all. Where an
edge of a face to keep lies farther off it than its tolerance, or the new
faces do not end at those edges or do not close with the kept ones to a
valid shell, the whole body is offset as before
([the patch](../../../third_party/vcpkg-ports/docs/offset-faces-that-stay-5946.md)).

The times before are bundle-dev-1209's row run (no run made for this
round), those after the OCCT lab's, on the same exact input, and
bundle-dev-1223's (`f3d.corpus_designs.10`), the design's own run and its
probe:

| The kernel's offset of #9's input body (31 faces) | before | with patch 5946 (lab) | with patch 5946 (bundle-dev-1223, own run / probe) |
|---|---|---|---|
| the cylinder, -0.972 mm (definitions 2 and 3) | 2.35 / 2.38 s, not valid, 23 faces | 0.01 to 0.15 s (run to run), valid, 31 faces | the three offsets of definitions 2 and 3, each: built in 0.05 to 0.08 s / 0.09 to 0.13 s |
| the cone beside it, -0.619 mm (definition 2's second offset) | 2.07 s, not valid | 0.01 s, valid, 31 faces | one of the three above |
| the regions the faces enclose, after each offset that is not valid | 0.49 / 0.50 / 0.31 s | not needed | none built |
| definition 3, with its thread (1.19 s) | 4.01 s | about 1.5 s expected | 3.06 s / 2.07 s |
| definition 2, with its thread (1.14 s) | 6.13 s, cut off | about 1.8 s expected | 1.69 s / 1.65 s |
| Thread3 (#9), the item | | | parametric in 5.63 s / 6.07 s |

The lab times the kernel's offset alone. The definitions' times expected
from it are sums of these and the thread's time before; the bundle check's
are read from its log.

The next check read (mitcad#6236), the second one of bundle-dev-1219, ran
later the same evening, but its tree was cut before the patch. So it is not
a second reading of the patch; it shows the same lines without it:

| Thread3 (#9), own run / probe | without the patch (bundle-dev-1219, second check) | with it (bundle-dev-1223) |
|---|---|---|
| the kernel's offsets of the body, each | 2.43 to 2.88 s / 2.52 to 2.81 s, not valid | 0.05 to 0.08 s / 0.09 to 0.13 s, built |
| the regions the faces enclose, each | 0.31 to 1.10 s / 0.41 to 0.62 s | none built |
| definition 2 | 6.21 s / 6.00 s, its whole share | 1.69 s / 1.65 s |
| definition 3 | 4.37 s / 4.55 s | 3.06 s / 2.07 s |
| the item | parametric in 8.80 s / 8.73 s | parametric in 5.63 s / 6.07 s |

Two later checks whose trees hold the patch give its second and third
reading (mitcad#6361), from the same lines of their logs:

| Thread3 (#9) with the patch, own run / probe | bundle-dev-1223 | bundle-dev-1231 | bundle-dev-1230 |
|---|---|---|---|
| the kernel's three offsets of the body, each | built in 0.05 to 0.08 s / 0.09 to 0.13 s | built in 0.04 to 0.08 s / 0.07 to 0.09 s | built in 0.04 to 0.10 s / 0.07 to 0.08 s |
| definition 2 | 1.69 s / 1.65 s | 2.87 s / 1.70 s | 1.78 s / 1.83 s |
| definition 3 | 3.06 s / 2.07 s | 1.62 s / 2.97 s | 1.51 s / 1.50 s |
| the item | parametric in 5.63 s / 6.07 s | parametric in 5.62 s / 5.50 s | parametric in 5.29 s / 5.51 s |

The columns are in the order the checks ran. The definitions' times are on
the import's clock (the log's "evaluated ahead in").

| Wanted (mitcad#5946, fourth round) | achieved / target | gap and cause |
|---|---|---|
| faces at distance 0 beside faces at distance 0 keep their edges and vertices | 1 / 1 | port patch 5946; `geometry.port.5946` |
| the kernel's offset of #9's input body valid and well inside the share | 1 / 1 (at most 0.15 s of 6 s in the lab, 0.13 s in bundle-dev-1223) | |
| Thread3 parametric and verified in five consecutive bundle checks | 5 / 5 (8 of 8 since the second round) | |
| definitions 2 and 3 each under 4 s in the bundle check's log | 2 / 2 (at most 2.87 s, in bundle-dev-1231, and 3.06 s, in bundle-dev-1223, over three checks; 6.13 and 4.01 s in bundle-dev-1209) | |

## The import's peak memory and the package's diagnosis runs (mitcad#5976)

The two rounds above removed the holders the code showed (each document's
evaluated history, the history's converted bodies). How much of the
reported growth that removes, and what holds the rest, only runs of the
package under its cap can tell. The trace's phase lines measured memory at
the phases only, so a run said what each phase began with, not which phase
held the most.

Now:

- **The peak and its phase.** While the trace is on, the `.f3d` import's
  memory guard keeps the highest resident memory it measures (every
  `MEMORY_POLL`, 0.1 s, also between the phase lines and in the documents
  imported side by side) with the phase the trace named last
  (`mitcad_import::memory_guard::PeakMemory`, `core/ffi-imports/src/f3d_import.rs`).
  The import of the design opened starts it and, at its end (also when it
  fails), traces one line: `import: [812.40] peak memory 9.5 GiB resident
  at [640.12] in Package.f3z: try 1 at timeline item 120 (9.5 GiB of
  20.0 GiB (…), 47 %); the process's own peak: 9.8 GiB`. The process's own
  peak (`VmHWM`, Linux) counts every moment the guard did not measure. In
  the application the line is in the import process's trace, and the
  application's log has it as `Import run of <file>: peak memory …`
  (mitcad#6684).
- **The CLI runs** (`tools/cli/f3d-reported-package-memory.py`): a
  diagnosis script, not a ctest (as `f3d-reported-package-test.py`,
  mitcad#2738: hours and up to 20 GB). It finds the package by its content
  id under `MITCAD_MITCAD_REPORTED` and runs both configurations above, the
  capped one in a systemd user scope (MemoryMax=20G, MemorySwapMax=4G) in
  the slice it runs in, and prints for each: the outcome (finished, the
  import's own error, or killed), the elapsed time, the peak and its phase,
  the tries of the design opened, its phase lines, what the documents and
  the replay released, the saved design reopened (`mitcad-cli info`) and
  the items of every design that fell back. It fails only when a run is
  killed, does not end, or its peak reaches the cap, or when the saved
  design does not open as the import left it (mitcad#6684, below).
- **The desktop runs** (`tools/f3d-package-memory-desktop.sh`, not a UI
  test either): File > Open of the package and File > Import of it into
  the demo design on a hidden Xvfb display, the whole run in a scope with
  the reported cap. It measures the application and its import process
  every second with the phase the application logged last, every 30 s how
  long the application takes to answer, and the scope's peak and
  out-of-memory kills, answers the import's dialogs, and checks that each
  way finishes, or ends with a failure the application reports while the
  design open stays as it was.

```sh
python3 tools/cli/f3d-reported-package-memory.py --cli build/dev/tools/cli/mitcad-cli \
  --work build/f3d-package-memory
systemd-run --user --scope -p MemoryMax=20G -p MemorySwapMax=4G -- \
  tools/f3d-package-memory-desktop.sh both
```

Test: `mitcad_import_base`'s `peak_tests` (the highest measurement keeps
its phase, the process's peak read from its status).

## Two suppressed fillets of an inserted document (mitcad#6069)

An import of a small design waited about 40 s for two suppressed fillets of
the document it inserts. `cli.f3d_tube_valley_end_rounding` imports a design
with the same two fillets with each try timed; its kept log of
bundle-dev-1207 says where the time goes:

| Fillet | Step | Time |
|---|---|---|
| Fillet1, 18.0 s | the kernel's own rounding, failed at a corner | 0.4 s |
| | the three valleys' weighted roundings through the tubes' node, each cut by its rods and the third tubes (`node_fillet`) | 10.9 s |
| | those three joined, then joined to the body | 6.2 s |
| | the result's checks and joins | 0.5 s |
| Fillet3, 22.4 s | the edges with their tangent chains, default tolerances, failed in the sets' order and in the body's | 6.4 s |
| | the ways past narrow faces, none | 0.6 s |
| | the same 0.1 % smaller, both failed | 6.6 s |
| | the selection alone, both failed | 7.1 s |
| | the selection alone at tight tolerances, built | 1.6 s |

**A kernel build that failed is not made again.** MitCad adds the edges of
the tangent chains to the selection first and tries the selection alone where
that fails. The kernel follows those chains itself, so both often give it the
same contours. Where a build fails in a contour's own rounding (no start, its
walk, another failure there) and at no corner, the fillet now remembers the
body, the contours with their radii and the settings, and leaves out the same
build later in the same fillet (`FailedBuild`, `geometry/src/dressup.cpp`).
The kernel reads the selected edges themselves only while the contours grow,
so the outcome is the same. For Fillet3 this leaves out 3.6 s, and 7.1 s where
the body's order gives the same contours too. The build in the body's order
itself stays: a contour's computation looks at the other contours, so their
order can change it.

**Why the two are evaluated at all.** A suppressed item's definition is taken
only when it builds. One that fails is tried on the bodies without its run,
then with the closed runs, and else stays a placeholder with the reason. No
check short of the evaluation tells which of these a fillet meets, so a
fillet brought in unevaluated could be a definition that never builds where
now there is a placeholder that says why. Fillet1 would not be spared
either: the retries of Fillet2, Fillet4 and Fillet7 build the closed runs
again, Fillet1 among them, and take its result from the cache only because it
was evaluated.

Test: `cli.f3d_tube_valley_end_rounding` (both fillets in with their
definitions; a kernel build of Fillet3 that fails is not made again). Since
port patch 6082 ([below](#the-suppressed-roundings-of-a-node-of-tubes-mitcad6082))
Fillet3's first build succeeds, so nothing is left out there any more and
the test asks that none of its builds fails. The leaving out itself is
tested on a small body, `geometry.fillet_failed_build_left_out`
(mitcad#6179): a pocket's rim rounded wider than its tightest bend, once as a
fillet does it and once with every build made again. The errors are the same,
and the builds made and left out are together those of the second run.

## The reading of a large package (mitcad#6090)

The reported package's run (mitcad#5976) never got past reading its file:
the inputs were found in 153 s, then one thread ran at 100 % with 9.30 GB
held until the run was stopped by hand after 2 h 11 min. Neither
`--time-limit 300` nor `--hang-limit 90` ended it.

**The standstill.** `StoredFile::link_histories` gives each history blob
its component by the items that name its operations. It makes a row for
each blob and each component whose items name at least one of them. The
operations' numbers count per component, so the lowest numbers are in
nearly every blob and named by nearly every component's items: the design
opened has 2 296 history blobs (4 651 operations in all, at most 48 in
one), and the rows were 5 260 151, close to every blob with every
component. For each row the rule asks whether another blob, or another
component, has as good a claim, and it looked through all the rows for
that: up to 2.8 × 10¹³ steps.

Now (`mitcad_import::f3d_links`) a row looks only at the rows of its own
blob and of its own component, which are in the rows' order, the most
named operations first. Of those still open (a blob without a component, a
component not taken) the first one that is not the row itself has the best
claim, and what is settled stays settled, so each group is passed over
once. The links are those of before, their order and ties included. The
rows are counted by operation number rather than each blob against every
item.

**The rest of the reading at that size**, read from the code (the
package's own run after this is mitcad#5976's):

- `link_by_bodies` takes the blobs the items do not tell apart, which
  here is nearly all of them, as nearly all the rows tie. It converted the
  bodies of all their states and kept them until the replay had gone past
  them: every body of 508 MB of history data at once. That fits the climb
  the reporter saw later, but it is not measured. Each body is now
  converted for its key alone and dropped (one that was converted before
  stays); the replay converts those it asks for again, which gives the
  same bodies. The blobs were scored against every stored blob, too; now
  only against those that hold one of their bodies.
- `merge_by_timeline` looked at every blob that has an item's number for
  each item; it now does so only for an item whose owner's blob lacks the
  number. The table of the merged states has a number for each blob and
  state: at most 85 MB here (4 652 states of 2 296 blobs), so it stays.
- Both parts of the reading (finding the inputs and the bodies) parse the
  same history blobs, each into its own records, and the bodies' stay to
  the end of the import. That is memory mitcad#5976 can look at.

**What the limits cover.** The reading runs on a thread of its own, which
the import now watches (`mitcad_import::read_watch`), with a hang limit or
without. The readers' loops count their steps in `mitcad-reading`
(`core/reading`): records and pointers followed, faces converted, history
states compared, the design's objects decoded, items whose inputs were
looked for, pieces of the file read from the disk. A reading asked to stop
ends at its next step on every thread, by unwinding to where it started,
and drops all it read; the healing of a body beside it stops as well
(`BuildOptions::stopped`).

| Limit | Ends the reading | The error |
|---|---|---|
| `time_limit` | once it is over, but not before the file was read for 30 s | "the import's time limit of … s was over before the file was read" |
| a stop | at once | "the import was stopped before the file was read" |
| `hang_limit` | after that many seconds without a step; a slow file that is read on is no hang | "the import stopped: reading the file made no progress for … s" |

The import then fails and the document stays as it was. The 30 s
(`READING_ROOM`) are there because a design whose limit is over still
takes its stored bodies (above), which must be read for it. The documents
the design refers to are read under the same limits; one ended by them is
reported as failed and its components stay empty, and the design goes on.
A stop leaves those documents the 30 s too: Stop and Keep What Is Imported
promises the remaining items as the file's bodies. A reading that does not
come to its next step within 30 s of being asked is no longer waited for
and counted in `abandoned_imports()`, as a try given up is.

**The trace** says when the linking starts, with the histories and rows,
and when it ended, with the time and how many histories the items and the
bodies linked; and every 30 s how many steps the reading has made.

Tests: `core.f3d-design` (`f3d_links`, there since mitcad#6465: the same
rows and links as the old rule on thousands of small made-up designs, and
160 000 rows looked at a few times each, by count), `core.import-replay`
(`read_watch`: each limit, the room after it, a slow reading that is no
hang, nothing left of an ended one),
`core.reading` (the steps, the end of a read and its threads) and
`core.f3d_import` (`test_reading_ended`: the time limit, the hang limit
and a cancel end a stalled reading with the error, the open design
unchanged and no thread left).

## The suppressed roundings of a node of tubes (mitcad#6082)

Design 9c3751cd, and fc1b7b7e, which opens it, spent about half of their
import on two suppressed roundings: #37 (the valleys where tubes meet at a
node, with a tangency weight) and #41 (the rims of the same tubes on a
plane, radius 1). Neither time was the rounding's own work:

- **#37, about 16 s.** Each valley's rolling ball surface is cut again
  with the weighted conic (`reweight_blends`, `geometry/src/blend.cpp`).
  The conic surface was a Gordon surface through sections, of 7 x 699
  poles and degree 6 x 24, while the walk it follows has 42 poles of
  degree 11. Every later step intersects that face: the cuts by the rods
  (7.6 s), by the third tubes (1.5 s), the fills' join (1.8 s) and the join
  to the body (3.5 s). The conic is now the rational quadratic across, 3
  poles, over the walk's own knots along (`conics_over_walk`): its rows
  (the two contacts, the corner with its weight and the weight) are
  interpolated there, and a span is split where the surface is off its
  sections. Where that does not reach the fit's tolerance in six rounds,
  the Gordon surface is built as before.
- **#41, about 25 s.** Six kernel builds at the default tolerances failed
  after 3.4 to 4.0 s each (the grown selection, the body's order, both
  0.1 % smaller, the design's own edges, their order) before the seventh,
  at tighter tolerances, built in 1.6 s. Each of the three rims starts
  with an edge 1e-6 mm long, and the kernel gave a rim that starts with an
  edge shorter than its tolerance a straight guide, the chord between the
  rim's ends. Port patch 6082 leaves that edge out of the guide: the first
  build is valid, in 0.12 s in the OCCT lab where it had failed after 2.5 s.

The times before are those of the ticket's traces. In bundle-dev-1215's
check (22.12.2026, wall clock) #37 took 4.62 s in 9c3751cd and 3.15 s in
fc1b7b7e, #41 0.12 s and 0.10 s; the conic surfaces have 3 x 80 poles. The
two imports took 31 s and 41 s, so both designs are back in the parts of
`f3d.corpus_designs`, 9c3751cd with a check time of 31 s.

## A copy takes the results of its document (mitcad#6081)

The design `6de035fa` (14 items, five inserted documents) took 238 to
244 s in the bundle checks of 22.12.2026. From the traces of two of them:

| Part of the import | run a | run b |
|---|---|---|
| Fillet12 of one document, in that document's replay | 41.7 s | 42.4 s |
| the replay of the other documents' items ends at | 142.3 s | 142.7 s |
| that document's copy: 145 features evaluated, of evaluation | 79.3 s | 76.3 s |
| of it Fillet12 / Fillet11 / Fillet9 again | 35.1 / 10.4 / 5.8 s | 33.1 / 11.6 / 4.3 s |

**Why they were evaluated again.** Nothing about the inputs differed. A
result is named by the uid of its feature: its bodies (`F83.b0`), the names
of their faces (`F83:fillet(…)`) and its version, which later results record
as read. The copy's features have uids of their own, so the cache had no
result for them; and since mitcad#5976 the document's results were dropped
before the copy was made.

**Now** a copy of another document (`Document::fill_component_copy`) takes
the document's results under its own names
(`core/model/src/recompute/copied.rs`). The rule is the cache's: every read
the evaluation recorded (parameter values, sketches, bodies, placements, the
join tolerance and the rest) must hold where the copy's recompute is, told in
the copy's uids, with each version replaced by that of the copy's result that
stands for it. The shapes are the same B-reps with their faces named by the
copies (`Kernel::copied_shape`); names are mapped as the copy's definitions
are, so that later features find them. The uids, names and versions are those
an evaluation gives. What is not taken:

- sketches, construction features and the other kinds the result store does
  not keep either: evaluated, and the features after them still taken, as
  their result is the same;
- sheet metal results, and features that read the whole assembly around them
  (an automatic cut scope, a Move of occurrences), a table or a library
  source: evaluated, with the features that read what they made.

What a feature remembers of the pieces it split bodies into comes along with
the copy, so that the pieces keep the ids the document's later features name.

`Document::keep_for_copies(true)` keeps the results until the copies are made
(`import_reference`, `core/ffi-imports/src/f3d_references.rs`). The copies share
their B-reps, so a document and its copy hold them once. From 70 % of the
memory limit on (`MEMORY_TIGHT`) they are dropped as before, when the
document is imported or once a copy of it is made.

The trace says after each copy "<n> results taken from its document; the
first evaluated apart in each component: [<feature>: <what differs>]".
Copies within a design take the design's own results too
([below](#second-arrangements-take-the-first-ones-results-mitcad5920)).

**Fillet12 in the replay.** Its first definition (one fillet of twelve edge
groups) is the one taken; it evaluates 35.7 s. The geometry kernel fails on
all groups at once in under a second, and they are built one by one: ten of
them in 1.2 to 2.2 s each, group 5 in 11.1 s (filled past a narrow face,
two tries of 4.8 s and 1.4 s) and group 6 in 12.0 s (built over the cut-outs,
10.8 s). The item's share is 20 s, so the definition gave way and the second
one (a fillet per group) was begun beside it. The second is not needed: the
first ended 39.6 s after it began, but the import looked at it only when the
second's share was over, 5 s later. **Now** the first definition that gave
way is looked at as soon as it has ended with a result (`Turns::take_ended`,
`Ahead::earlier`); the wait for the other goes on after it if it is not
taken. Shares and times are as they were.

Tests: `core.model` (`copy_source_tests`: a copy that takes the results has
the bodies, versions and names of one that evaluates every feature; a feature
whose input differs is evaluated, and what differs is said), `core.import`
(`fill_workers_5920_tests`, `ahead_tests`, `watchdog_tests`),
`cli.import_f3d_package_references_kept_for_copies` and
`f3d-relationship-contexts-test.cmake` (the design above: no copy evaluates
for 10 s or more). The import's new time is read from the bundle check that
carries this.

### Fillet12's two rib tops under a boss's foot (mitcad#6214)

The first trace with the copies' results (bundle-dev-1221, 22.12.2026): the
design imports in 173 s, Fillet12 still takes 44.5 s of it.

**Where the kernel failed.** Fillet12 rounds with 10 the twelve short edges
where ribs 3 mm wide and 5 mm high meet the box's walls (their tops lie
10 mm below the contact on the wall). On one wall stand two slotted bosses
with a chamfered foot, 110 mm apart. Beside each a rib ends its rounding under
that foot: the contact on the wall runs under the foot's circle 2.7 mm before
the rib's far side and does not come back. The kernel's rounding stopped there
and its corner at that side's vertex failed ("the rounding's end does not meet
the face at the end"): two of the 24 ends, one of group 5 and one of group 6,
each the other's mirror image. So the twelve failed together, 0.5 s, and were
built one by one, each group on the whole body: the ten others in 1.5 to 2.0 s,
group 5 filled past the bosses' feet in 11.3 s, group 6 over the cut-outs in
13.1 s.

**Now** the kernel makes those ends itself (port patch 6214,
[its notes](../../../third_party/vcpkg-ports/docs/fillet-end-under-the-foot-of-a-boss-6214.md)):
the rounding runs on straight to the rib's side, cut by the foot. Shown on a
rib and a boss of these sizes in OCCT alone; that the design's twelve are
built together is read by the row's check script in the import's trace, and
the row compares the result with the file's bodies as before.

**The early pick-up** was no fault. The first definition was given to its
worker at 78.57 s of the trace and evaluated for 40.05 s of the import's clock,
which moves more slowly than the trace's under a check's load (`now` in
`core/model-base/src/monitor.rs`: 20 s of it were 21.1 and 21.6 s of the
trace's). It gave way at its share, 20 s, when the second began; the
second's share ended 20 s after that, at 40.00 s of that clock, 0.05 s before
the first ended. So there was nothing to pick up during the second's share.
The import then looked for further edge guesses for 1.1 s and took the first.
The trace now says when a definition that gave way ends on its worker ("gave
way and has ended on its worker with a result, after ..."), and, when it is
taken, how long ago it ended or that it is still waited for.

**What keeps the import above 60 s**, times of that trace: Fillet11
12.7 s (36 edge groups built together in 10.2 s), Chamfer5 9.0 s, Fillet9
5.6 s, Fillet10 5.1 s, Thread4 3.6 s, Fillet8 2.9 s, Fillet13 and Thread1
2.2 s each; without Fillet12's 44.5 s the rest is about 129 s. The row stays a
test of its own.

Tests: `geometry.port.6214`; the design's `check script:`
(`f3d-relationship-contexts-test.cmake`: every rounding of edge groups apart in
the design is built in one go).

## Texts extruded with their plates (mitcad#6080)

A reported design (the spring generator of
[mitcad#4857's section](#tests-of-single-designs-over-five-minutes-mitcad4857))
raises the texts of five small plates in four extrusions of one sketch.
They took nearly all of every recompute that reaches them: of 20.7 s after
a change of its length in a bundle check, F26 8.4 s, F27 1.3 s, F28 7.2 s
and F29 1.8 s; its import spent 54 s in these four items.

**Which step.** F26 and F28 make the plates: their profiles are the
plates' areas round the letters, the letters and the letters' counters,
61 regions in F26 and 27 in F28. Each region was swept on its own and the solids
were united. The spline walls of a letter lie on those of the plate's hole
round it, so the union had to find every such pair and take it away, to
give the plain plates (six faces each) back. F29 raises letters up to a
face: each letter's solid was swept past the face's plane and cut off
there by a boolean of its own. (Read from the code and from the kept
outputs of the checks, which have each feature's time but not the steps
within it.)

**The import** evaluated F26 three times, F27 and F28 twice: before a
text's extrusion is replayed, a text that the installed font draws
otherwise takes the file's letters
([*Texts drawn with the file's own letters*](f3d-history.md#texts-drawn-with-the-files-own-letters-mitcad3875)),
an edit of the sketch. The edit before
F27 (two texts) and the one before F29 (one text) each evaluated every
extrusion of the sketch again. In the report that is the items'
`translation` step: 10.7 s of F27's 14.4 s, 22.0 s of F29's 24.8 s.

Now:

- **Regions that fill each other's holes are one region before the sweep**
  (`geometry/src/profile_fill.cpp`, `filled_regions`): a hole whose loop
  is, segment by segment, another selected region's outer loop is no hole
  of their union, and the union is made by leaving both loops out. The
  comparison is exact (the regions of one sketch share their segments), so
  the area is the same area; regions that touch in any other way are
  united as solids as before. F26 sweeps three rectangles, F28 two. The
  caps hold the names of all the regions, as the union gave them. A
  tapered extrusion merges its profiles as faces, as before.
- **An untapered side up to a plane parallel to its profile is swept
  straight to it** (`even_reach`, `geometry/src/sweep.cpp`): the far cap
  lies on the plane, with the names it had. Slanted planes, curved faces,
  bodies and faces that are not continued past their edges are reached as
  before.
- **An extrusion reads its own regions of the sketch, not the sketch**
  (`Read::Profiles`, `core/model/src/features/extrude/profile_read.rs`):
  the edit before F29 changes a text that F26 and F27 do not take, so both
  keep their results, and only F28 is evaluated again. The edit before F27
  changes letters F26 takes: it is evaluated again, now as three
  rectangles. The same holds for a user who edits one text of a sketch
  with several. A linked projection of the sketch that no longer follows
  its source is a change for all its extrusions, although the projection
  keeps its last geometry.

What is left of the four is the union of the raised letters with the
plates (F27, F29).

Tests: `geometry.extrude_filled_regions` (the regions, a plate with its
letter, the hole of an unselected counter, sides up to parallel and
slanted planes), `text_profiles_apart_6080_tests.rs` (which extrusions a
changed text and a lost projection evaluate).

## Second arrangements take the first one's results (mitcad#5920)

With the fills on eight threads (above) and before copies took their
documents' results (mitcad#6081), the import of
`cli.f3d_relationship_slides_inside_copy` still took 295 s on its own clock
in a bundle check of 22.12.2026. Its kept trace:

| Part of the import | seconds |
|---|---|
| the linked documents' own imports, side by side | 51 |
| the fills inside the inserted sub-assembly's own import | 54 |
| the design's fill: the sub-assembly's first arrangement (207 features) | 54 |
| the design's fill: its second arrangement (155 features) | 52 |
| the design's fill: the wheel assembly's first and second arrangement | 16 + 14 |
| the design's fill: the other documents | 6 |
| the occurrences inside placed: no feature evaluated | 15 (18 in another check) |
| the captured positions among the items, 0.8 to 4.0 s each | about 20 |

More threads did not help the fills: the components of a copy read each other
(a sketch on a neighbour's edges and what is made of it), so most of a copy
is one chain. What was left was work done again:

- **A second arrangement** (a document whose occurrences the design arranges
  differently on two paths) is filled from the first one's copy, and evaluated
  every feature of the components it does not share. mitcad#6081 lets the
  first copy take its document's results, but not a copy within the design.
  **Now** `Document::fill_component_sharing` and
  `Document::make_unique_sharing` take the results of the design's own last
  recompute by the same rule (`WithinDesign`,
  `core/model/src/recompute/copied.rs`). What the copy shares stands for
  itself. The placements above the copied component cancel out of a link
  between two components below it (mitcad#5053), so such a read holds
  wherever the copy is placed. A feature that reads something outside the
  copied component is evaluated, as before.
- **The occurrences inside** are placed in one step (mitcad#4857) that the
  model refused as a whole, and each was then placed in a step of its own: 189
  recomputes of the whole design at some 0.08 s. That it was refused is read
  from those times. The cause that fits them is a large rigid group: a
  member's move takes the others along, and what the file's rounded matrices
  are off by doubled with every member, past what is straightened at the end
  of a step. **Now** `Document::set_occurrence_transforms` straightens each
  move's placements as the move's own step would have.
- **A captured position** made a feature in each filled component it reaches
  into, up to 27, with a recompute of the design after each. **Now** they are
  added in one step (`capture_inside`, `core/import-replay/src/references.rs`);
  where that step is refused, one by one as before.

The trace says after each component made unique how many results it took, and
"the occurrences inside placed in <n> recomputes of the design": 1, unless the
step was refused as a whole. The test prints those with the threads, the
features the copies evaluated and the results they took
(`mitcad_slow_trace_steps`, `tools/cli/slow-steps.cmake`), and so does
`cli.f3d_mirrored_assembly` (82 to 117 s in the checks), whose trace was not
kept before.

Tests: `shared_copies_5920_tests.rs` (a second arrangement and a component
made unique take the results and are what an evaluation of every feature
gives; a sibling's projected line; a line outside the copied component),
`occurrence_moves_4857_tests.rs` (forty members of a rigid group placed in one
recompute), `core/import-replay/src/references.rs` (a captured position in two
components is one step). The expectations of both imports are unchanged; their
new times are read from the bundle check that carries this.

### A sketch that is the same on a finished neighbour

The next bundle check (bundle-dev-1229) took 138 s, 124 s on the import's
clock. The first arrangements took nearly all their results and the
occurrences inside were placed in one recompute, but the second arrangements
still evaluated the slow features of one component, a bearing's cage: 29.5 s
in the wheel assembly's, 21.8 s in the sub-assembly's.

The cage's sketch projects an edge of the bearing's ring. A second
arrangement copies the cage, which reads the ring, and shares the ring, which
reads nothing outside itself. In the document the ring gets roundings, cuts
and threads after the cage. The copy of the cage comes after all of them, so
its sketch reads the finished ring where the first one read the ring before
them: another version of the body, and everything made of the sketch was
evaluated again. The seal beside it does the same.

**Now** the copy's sketch, which is evaluated in either case, is compared with
the sketch it copies (`Copied::note_same`,
`core/model/src/recompute/copied.rs`). Where a feature takes the same from both
(`SketchOutput::difference`: frames, solved geometry, regions and texts), what
is made of the sketch is taken. Where a later feature of the neighbour did
change what the sketch projects, it is evaluated as before. How the
projections followed their edges is no part of the comparison: no feature is
built from it, but an extrusion's own read of its regions still tells it
(mitcad#6080).

What is left are the cage's two slow features in the bearing's own import,
11 s each, one after the other:

- **The offset of its pockets' faces** intersects the offset faces twice. The
  kernel first offsets the 8 moved faces with those that meet them, 56 of the
  88 (mitcad#5946), gives that up and offsets all 88: 6.2 and 5.4 s of
  intersections. Which of its conditions makes it give up the trace does not
  say; `MITCAD_OFFSET_DUMP` writes the body, to be tried in the OCCT lab.
- **The split by a plane** said nothing of its steps. It now writes a
  `split body trace:` line, and the test prints the kernel's offsets and
  splits of 5 s or more ("slow in the kernel").

### Rounding in a copied sketch, and a split's list of pieces

The comparison first asked for equal numbers, and the next check
(bundle-dev-1238, 183.5 s, 166 s on the import's clock) refused both sketches:
the second arrangements evaluated as many features as before, 44.4 and 42.4 s.
The bodies made of them agree in every printed digit but for the sign of some
zeros (0.000000 and -0.000000), so what differs is taken to be rounding: the
projected edge's numbers went through the ring's later operations.

**Now** positions are the same within 1e-8 mm
(`core/sketch/src/gives_same.rs`), a tenth of the distance within which the
geometry kernel takes two points for one, and a millionth of the import's
tolerance. Angles and directions count by how far they move the geometry.
Kinds, names and counts must be equal. Where a sketch is refused, the trace's
"the first evaluated apart in each component" says which part of it differs
first and by how much: "(geometry by 3.1e-7 mm)". An extrusion's read of its regions gets the key an evaluation of the copy gives.

The same trace showed the split by a plane at 9.3 s in the bearing's own
import, 1.2 s of it in the kernel's split. The feature also listed its pieces
for the Split Body panel, with a point inside each: a half ring's centre of
mass lies outside it, so the point was sought on a grid, and the distances of
16 candidates measured to every face of the piece, which is the likely place
of the rest. Only the open command's preview shows that list, so only it makes
it (`Read::PiecesUnlisted`): the split and its version are the same without.

With both, the import took 57 s in the next check (bundle-dev-1244): the two
second arrangements 0.3 s of evaluation together, the split 1.2 s. The copied
seal's sketch is still evaluated, as it should be: what it projects lies up to
0.1 mm elsewhere on the finished ring.

Tests: `shared_copies_5920_tests.rs` (what is made of a sketch on a neighbour
rounded later is taken, also with rounding in its numbers; on a neighbour made
longer later, evaluated, by a nanometre too; what the comparison covers),
`gives_same.rs` (angles over a full turn, kinds), `split_body_keep_tests.rs`
(a split evaluated without its list lists its pieces in the preview).

## The nut's roundings and chamfers: the whole body set up again and again (mitcad#4855, fifth round)

`cli.chamfer_remnants_reported` took 116 to 133 s in bundle-dev-1207 to
-1209, `cli.chamfer_end_wall_reported` 108 to 141 s and
`cli.dressup_blend_remnants_reported` 82 to 121 s; the limit is 100 s. A
steps.log of each, kept in a check slot, gives these steps (seconds of the
features' 128, 126 and 79 s):

| Step | remnants | end wall | blend | What it did |
|---|---|---|---|---|
| F92 Fillet5, ended on its end planes | 24.7 | 22.6 | 17 | three rebuilds, none kept; the edges end on strips that run on smoothly, left out since mitcad#6060 (after these logs) |
| F150 Fillet5, four tries past the narrow faces | 18.3 | 18.8 | 11.0 | all four find nothing: in the first test 2.0 and 2.7 s without walls, 5.2 and 8.3 s with walls |
| F173 Fillet33 and F223 Fillet37, carried on past the chains' ends | about 11 | 6.3 | 4.6 | eight edges with two ends each; nothing carried on; not changed in this round (below) |
| F178 Chamfer7, the space past the narrow face filled | | 6.9 | | one edge, two faces beside it |
| F138 Fillet7, whether it ran past an end plane | 1.9 | 5.0 | about 1.4 | two ends looked at; it ran past none |

F150's tries, the steps of F178 and F138 and the way of convex edges past a
chain's end have one thing in common: small shapes were intersected with the
whole body, whose modelled threads the geometry kernel then sets up for each.
Now, with the same results:

- **The body's part round the regions is cut out once** (`OverflowParts`,
  `geometry/src/cutouts.cpp`). `fill_overflow` already cut out the part of
  the body in the box it looks for regions in (mitcad#4396), but anew for
  each face, and with each edge at a corner apart for each edge of each
  face, all in one and the same box. The parts are now kept for the whole
  search and for the next tries of the same body. The part for the walls
  reaches as far as a wall can be continued under its face, so that the two
  booleans that continue a wall take the part too, not the whole body.
- **A body fallen apart is refused before its faces are joined**
  (`pieces_not_parted`). A piece goes back with the walls only where the
  plane of a wall's face parts it from the selected edges' piece
  (mitcad#5988). Joining faces does not change the pieces, so where one has
  no such plane the try ends there. Both of F150's tries with walls end so.
- **The corner past a convex chain's end is looked at near the end first**
  (`carried_on_past_ends`, `BodyPartNear`, `geometry/src/dressup.cpp`), and
  against the body's part round the ends. Over the whole run through the
  body only where that tells too little: where the material on the end plane
  goes on to within twice the space's width of the stretch looked at.
- **Whether two shapes come within the tolerance, not their distance**
  (`within_distance`): the end planes and the faces past them
  (`end_planes` in its exact form, `runs_along_past`,
  `ended_where_run_past`).

A try's line in the trace now ends with its steps' times (the regions, the
booleans, the faces joined, the check), the step that carries a rounding on
marks how many ends it looked past, and `slow-steps.cmake` prints the
searches of 1 s or more (`slow search`).

In the bundle checks bundle-dev-1229 and -1235 `cli.chamfer_remnants_reported`
took 86 and 88 s. F92 was under 1 s (mitcad#6060) and F150 15.5 and 14.6 s
(26.4 s before, its other steps with it). F173 and F223 still took 6 s each in
the step past a chain's end. Their lines lack the convex way's mark, so they
take the way of concave edges (`filled_on_past_ends`), which was not changed.
Its line now says how many ends it looked at by points of the body and how many corners it cut with the whole
body, with the seconds of each, so that the next check's log names the part
that takes the time.

The three tests open three different designs (three states of the nut), so
they have no recompute to share.

Tests: `geometry.overflow_found` (a part kept for the next search, which
finds the same; a piece that can go back with the walls and one that cannot,
refused before the faces are joined), `geometry.fillet_carried_past_end`
(the volume exact, as before) and the three tests, their expectations
unchanged.

## The undo steps of a large assembly, and the end at the time limit (mitcad#5976)

The reported package measured again on 23.12.2026, with the reading of the
file fixed (mitcad#6090), gave two faults. The figures are from the capped
run: 2 threads, `--hang-limit 90 --time-limit 300`, a 20 GiB cgroup limit.

- **The memory.** The root design's try started at 528.8 s with 4.9 GiB.
  At 558.8 s, before its first timeline item, it held 17.3 GiB. The trace
  places the growth between "the design's replay starts" (528.9 s) and
  "components and occurrences made: 3174 occurrences" (564.4 s), so it is
  in making the components and occurrences. The default-thread run shows
  the same: 5.4 GiB to 19.1 GiB at the same point. After that, memory grew
  by some 3 MiB per item (default threads: 19.1 GiB to 24 GiB over 1640
  items) until the cap ended the run.
  - **Cause.** Every command keeps the state it replaces as an undo step,
    a copy of the whole definition (`Document::commit`): its parameters,
    its assembly with all occurrences made so far, and the body names. The
    import merges those steps into one only at its end (`merge_undo` in
    `replay_design`). One command per occurrence therefore kept a copy per
    occurrence, which grows with the square of the occurrences. Every
    later item's commands kept one more copy of the 3174 occurrences.
  - **Now**, with `Options::undo_label` set (the import is one undo step,
    as the application and `mitcad-cli` ask):
    - The commands before the timeline (components, occurrences,
      placements, the filled copies) join one step as they are made
      (`Document::merge_undo_as_made`). Nothing takes those commands back
      one by one.
    - Between the timeline's items, the steps the item made are merged into
      the import's step (`Importer::merge_steps_behind`). An item goes back
      only to undo depths it recorded itself. The two records that outlive
      an item are kept right: the accepted deviations taken back with the
      document (`deviated_log`) stand at the merged step, and deviating
      definitions recorded on states that are gone are dropped.
    - The import then holds the state before it, the state now and one
      item's steps, whatever the number of occurrences and items. Undo
      takes the whole import back in one step, as before.
- **The time limit.** At 300 s every modeling item said "the import's
  time limit was reached", but every item left was still walked one by
  one. Each took its own history state, and the sketches, planes and
  joints were imported. That went on 17 more minutes (capped) and 12
  (default threads), until the hang limit or the memory ended it.
  - **Now** the replay stops walking at the first item after the limit
    (`Importer::end_walk`). Every item left gets its report entry
    with the reason ("the import's time limit was reached", or the
    memory, the stop or the hang that the import checks first).
  - The modeling items left take the file's last history state together,
    as one base feature that stands in for them all (`Importer::finish`).
    The other items left come in skipped. No fallback is added, and none
    is silent: each item says why it was not tried, as before.
  - Without fallbacks (`--no-fallback`) the modeling items left are
    skipped too.
  - The linked documents imported after the limit end the same way: one
    base feature each.

The release of what the root design's copies evaluate, the phase after
"the components of other documents filled", is unchanged. A new run of the
package (the commands in the section on the peak memory above) gives the
figures with this in place.

Tests: `core/import/src/tests/undo_and_time_limit_5976_tests.rs` (synthetic
designs with the mock kernel):

- 60 occurrences are made with at most two undo steps held, and the
  import is still one step that undo takes back.
- 60 sketches hold no more undo steps than 3 do.
- 63 items after the time limit: none is walked (no item has a time of its
  own), every one names the limit, the sketch comes in skipped and the
  modeling items take the last state as one base feature.

`DesignReport::undo_steps_held` (not in the report's JSON) gives the most
steps held. The time-limit cases of `fallback_tests.rs` now expect the
sketch skipped. `timeline_note_tests.rs` makes its fallbacks with items
that hung in an earlier try instead of the time limit, so that its sketch
is still imported.

## What still grew after the undo steps were merged (mitcad#6475)

Read from the traces of 23.12.2026 (made before the section above), without
a new run. They rule out two suspects and name what the merging did not
reach.

- **Not the holders.** Filling the root design's copies of its documents
  added about 0.1 GiB (19.3 to 19.4 GiB in the capped run, 565 to 575 s).
  The result cache held 110 to 123 MiB in both runs. The fill took 10 to
  16 s and the comparison of the final bodies at most 3 s in each design, so
  neither is what ran on for minutes after the time limit.
- **The commands after the timeline.** A linked design with 1757 bodies had
  its final bodies compared at 335.6 s and ended at 344.7 s, some 1.7 GiB
  larger. The merging ended with the timeline, and after it every body's
  name, folder, material and appearance, every light bulb and every position
  inside a copy is a command, each with a copy of the whole definition.
  - **Now** they join the import's step as they are made
    (`replay_design`).
- **One captured position.** Four captured positions of two linked designs
  took 14 to 30 s and 1.1 to 1.2 GiB each. The steps were merged between the
  items, not inside one. The positions inside a copy go in as one step
  (mitcad#5920), but where a single component's were refused every component
  got a step and a recompute of its own. That this is what happened there
  is inferred: one of the four was reported as skipped, so its growth came
  from the positions inside, and the trace has no line of a refusal.
  - **Now** the refused component is left out with its reason and the others
    still go in together (`capture_inside`, which traces how many were
    refused). A captured position's own components are one undo step as they
    are made (`Importer::in_one_step`).
- **The newest command stays a step of its own** while they are merged
  (`Document::merge_undo_as_made`), so that an importer that takes a failed
  feature back takes back that one, not everything merged before it.

**Memory that stays low.** In the capped run the memory was low at the root
design's first item. The import then walked 1000 items, each taking its own
history state, for ten minutes, until the kernel did not return and the
import ended with an error and nothing saved.

- **Now** the walk ends once the memory has been low for 100 items in a row
  (`ITEMS_LOW_ON_MEMORY`), as at the time limit (`Importer::end_walk`): the
  modeling items left take the file's last history state together, the
  sketches, planes and joints left come in skipped with "the import ran low
  on memory", and the report's warning names the item it stopped at. The
  import ends with what it has.
- One definition that needed too much memory is still only its own item's
  loss: the memory recovers once it is cut short, and the count starts again.

**Where the occurrences stand.** They start where the file has them at the
end of its timeline. A captured position or a joint replayed before the walk
ended can have moved them, and the later one that moved them on is left out:
they stood where the file had them in the middle of its timeline.

- **Now** the end of the walk puts those that are away back
  (`Importer::place_at_file_ends`): a captured position in each component
  concerned, with the file's own placements. Any that still do not stand
  there are counted in a warning.

Tests: `core/import/src/tests/large_import_6475_tests.rs` (light bulbs and a
captured position in many components hold as few undo steps for 60 as for 3;
an import whose memory stays low ends after 100 items with the file's body
and the occurrence at the file's last position),
`core/import-replay/src/references.rs` (one refused component among 40: one
step, one recompute) and `core/model/src/merged_undo_6475_tests.rs` (the
newest merged command is taken back alone).

## The shell design's import in the bundle checks (mitcad#6589)

`cli.f3d_rounded_shell_wall` imports the shell design (`cb878d35`) with the
document it inserts. In 23 passing checks of 23 and 24 December 2026 on the
machine of the check runs it took 136 s on average, 266 s at most. The same
import took 46 s on a cluster node in bundle-dev-1229. Two causes:

**It ran on the machine of the check runs only.** Since mitcad#6179 it was
the setup test of a fixture, as it writes the two walls that
`cli.f3d_rounded_shell_wall_cut` reads, and the test runner never gives a
fixture's setup to a cluster node. That machine builds the next bundle
meanwhile: the import used 199 s of processor time there against 108 s on
the node, and it mostly waited for a processor (an evaluation of 2.1 s on
the import's clock took 8.2 s). The cut's test now runs after it by
`DEPENDS`, without a fixture, and the import is labelled `node-only`.

**The trace cut two walls that lie on each other.** The final wall and the
stored one are up to 0.0062 mm apart. The import trace cut the one by the
other before it measured them. The cut told no piece in either trace read: it
ran to the end of its 4 s, which are seconds of the import's clock, about 14
and 20 s of the wall clock in those two checks (22 and 30 s for the whole
comparison). The boolean given up then ran on beside the comparison. The
trace now cuts a body after it is measured, and only where its surfaces are
not known to lie within 0.01 mm of the stored one's
(`not_cut_as_coincident`, `core/import-replay/src/refs.rs`), the limit the
comparison's own boolean differences have. The line `material only in the
replay ...` then gives the distance. An import without the trace makes no
such cut and is as before.

| Where the time went (bundle-dev-1257c, 128 s) | Wall clock |
|---|---|
| the inserted document, its suppressed roundings among its items | 63 s |
| the design's own 15 items | 41 s |
| the final comparison: the trace's cut | about 14 s |
| the final comparison: the bodies measured | 7 s |

Tests: `cli.f3d_rounded_shell_wall`, which asks for the trace's words. That a cut
stops at its time stays tested by `cli.f3d_rounded_shell_wall_cut`,
`core.bridge` and the other tests of `trace_cut_tests`.

## The same clips and spaces looked for again past the narrow faces (mitcad#6557)

`cli.f3d_stored_profile_face` took mostly 61 to 80 s on the nodes until
22.12.2026, and 106 to 132 s from that evening on (one run 150 s), with half
as much processor time again. Of the changes that came to dev between the two,
mitcad#5873's is the one in this search: a face that ends in a point where
the chain goes straight on keeps its regions to its own stretch, so that a
space past it is found where none was before. That it is the cause is read
from the code; no run without it was made. Four checks since then took 64 to
71 s: all four, and none of the slow ones, carried the branches of
mitcad#6209, mitcad#6216, mitcad#6219 and mitcad#6220, not on dev yet.

The kept `steps.log` of four imports (two checks, both versions of the
design) says where the time goes:

- One chamfer, item #22, takes 38 to 42 s of the import's 40 to 44 s. Its
  first four definitions are built and refused; the fifth, with every edge
  the state lost, is its state and takes 0.15 s.
- Those four make 116 searches past the narrow faces, 31 to 40 s together,
  nearly all of it looking for the regions. The body has 65 faces: the time
  is many small booleans, not a few large ones.
- 6 to 9 s of that is a try with walls looking for the spaces past the far
  edges exactly as the try without walls before it did.

The search made much of this again from the same input. `OverflowParts`,
which already kept the parts of the body cut out for the tries of one body,
now keeps these too:

- **The spaces past the far edges**, for each face (or each edge at a
  corner) and each way of looking. The try with walls takes those of the try
  without walls and looks for the walls only.
- **A box's part on one side of a face.** With each edge at a corner apart,
  every edge is looked at in one box, and the faces at a corner were cut
  into that box anew for each edge and each of its two faces.
- **The clip by the faces at an edge's ends**, the same for both faces of
  the edge.

Two more steps are left out: the side of a plane that cannot hold the
edge's middle is no longer made and then dropped, and a clip is made only
when the try that needs it comes (often the one before it has found the
space). The regions, their order and the bodies built on them are the same.

The definitions tried and their order are as they were: the import takes the
first that gives the state, and which that is does not depend on the time.

Tests: `geometry.overflow_found` (the spaces kept fill the same body, with
the volumes worked out by hand; one clip and four sides for a nose narrow on
both sides of its edge). The next bundle check's `steps.log` shows the time
of the searches (`regions`).

### The second round

With that on dev the test took 111 s in a check of 24.12.2026 (102 and 109 s
in two before it), against 63 and 66 s in two checks that also carried the
branches of mitcad#6216 and mitcad#6219. Their logs side by side:

| | Slow check | Quick check |
|---|---|---|
| Definition 1 | 5.7 and 5.8 s | 2.7 and 2.6 s |
| Definition 2 | 24.0 and 23.9 s | 24.6 and 20.8 s |
| Definition 3 | 8.4 and 7.3 s, refused | 2.9 and 3.6 s, taken |
| Definition 4 | 22.0 and 21.6 s | not waited for |

The difference is one bevel along six edges, two of them on one face with a
notch between. The geometry kernel refused it ("the bevel along an edge and
the bevel of another edge intersect each other"), and the search past the
narrow faces followed. In the quick checks the kernel builds it at once, and
definition 3 is the state. That is the case of mitcad#6219's port patch
(bevels on both sides of a notch in one side face joined over it).
mitcad#6216's patch is for roundings, and its change that leaves out a
group's way past the narrow faces is in the fillet's groups
(`groups_apart`), which a chamfer never enters: definition 2 takes as long
in both checks.

A chamfer's searches are repeated on bodies cleared to 1.5, 2.2 and 3 times
its reach at an end. These are different bodies (their faces are split
otherwise), so none of those ways can be left out as run already. What can be
told without looking is now left out:

- **Walls past a plane the whole body near by lies under.** Told by the
  edges and vertices of the body's part near the edge.
- **The clipped regions of a face whose whole region holds nothing within
  reach** of the far edge and the selected edges: a part of it holds nothing
  there either.
- **The chamfer or fillet on a filled body an earlier try failed on**, where
  the two bodies are the same, part by part (`same_in_order`).

The try's line in the trace counts the first two (`walls left out`, `clips
left out`) and names the earlier try for the third. Tests:
`geometry.overflow_found` (left out, same in order).

### The third round

With both rounds the test took 113 s in a check of 24.12.2026 (108 to 111 s
in the three before it), so the skips did not shorten it. The kept `steps.log` shows
waiting, not only work: definition 2 of the chamfer ran alone for 23 s, since
definitions 3 to 5 (the edges the history state lost) were looked for only
once it had given way, and definition 4 took as long again after it.
mitcad#6804 ([below](#a-fillets-next-guesses-found-while-the-one-before-them-runs-mitcad6804))
finds them while definition 2 runs. With it the test took 61 to 73 s in six
checks of 25.12.2026, with as much processor time as before.

## The package's diagnosis scripts tested on a small one (mitcad#6684)

The two scripts that import the reported package
([above](#the-imports-peak-memory-and-the-packages-diagnosis-runs-mitcad5976))
had never been run. Reading them against the program before their runs of
hours found faults that would have spoiled those runs:

| Script | Fault | Now |
|---|---|---|
| CLI | The reopened design's report was read under a key that `info --json` does not have, so every design would have had "no bodies" | The text report is read, and its bodies, components and placed bodies are compared with those the import printed (names, volumes, areas, centers, boxes) |
| CLI | One body that cannot be placed ends the JSON report with an error | The text report names it and goes on |
| CLI | Only the opened design's fallbacks were listed; a package's are in its documents | Every document at any depth: linked or not, its items by outcome, its stored solids matched, its fallbacks |
| Desktop | The application's memory was the import process's, counted twice (`ui_app_pid` gives the first child) | The application and every process it started, each once, every second |
| Desktop | Nobody answered Keep the Imported Bodies? or the dialog for a document that is not in the package: the import would have waited for hours | Both answered with their defaults and printed |
| Desktop | An import process killed for memory passed as "a controlled failure" | A failure, by the application's words and by the scope's count of kills |
| Desktop | A design made but not read or not inserted was no end | It is one, with its message |
| Desktop | The import's tries and its peak with its phase stayed in the import process's trace | The application logs them, and the script prints them |
| Desktop | The application's memory before the import counted: a small package, imported between two measurements, had its peak before the import's first line and no phase (mitcad#6557) | Measured from the import's first line on, and also when the import asks about its bodies |
| Desktop | The peak's line counted as a try when its phase was a try's start: one try read as two (mitcad#6557) | Only the lines of the tries count |

Tests: `cli.f3d_package_memory_script`, and app.unit's
`importItemProgressTests`, which reads the trace's lines. The reported
package's own figures come from its runs only.

## A fillet's next guesses found while the one before them runs (mitcad#6804)

`cli.f3d_reported_symmetric_extent` took 68 to 85 s until its design's second
rounding came in parametric (mitcad#6518), and 118 to 141 s in every check
after it. The kept output of one check (127.6 s) says where the time went:

| part | time |
|---|---|
| the last rounding (Fillet5) | 62.7 s |
| the saved design opened, every feature evaluated again | 27.7 s |
| Fillet2 | 14.6 s |
| Fillet1 | 10.8 s |
| the other items and the import's own work | about 12 s |

Fillet5 fails on the replay's body with the edges the file names, at once
(8.8 s) and one chain at a time (11 s), and only then were the edges its
history state lost looked for: their four definitions ran side by side
(24.8 s) after 11 s in which the workers had nothing to do. On the state's
body exactly the same three steps came again (6.0, 6.2 and 12.6 s), and there
one of the guesses is taken.

- **The next guesses while a definition runs.** While the import waits for a
  fillet's or chamfer's definition on its worker and another worker would
  have nothing to evaluate, it finds the next edge guesses (`Guesses`, one
  history state at a time as before) and gives them to the workers. It comes
  to them only where it would have looked for them: when every definition
  before them was tried and none was taken. So the definition taken and the
  report are those of one thread; where a definition before them is taken,
  the guesses' workers are cut short like any others.
- **A retry on the state exactly** (mitcad#283) evaluates the definitions
  after the first beside it from the start. In a first try the first
  definition is usually the one taken and has the processors for itself; in a
  retry of a fillet or chamfer every definition, the first too, has just
  failed.

The saved design is opened with the results the import handed over
(`import-f3d --result-store`), as the application opens an import;
`cli.f3d_reported_symmetric_extent_opened` keeps the opening that evaluates
every feature.

In the first check with this Fillet5 took 30.1 s on the import's clock
(62.7 s before) and the opening with the import's results 1.6 s. The check
ran on a loaded node (its tests took a median of 2.4 times their usual wall
time), so the import's own wall time (254 s) does not measure the change.

Not changed: why Fillet5 builds on the state's body only, and the search for a
closer definition after Fillet2's first one, which is the one taken (about
11 s).

Tests: `guesses_ahead_6804_tests` (a guess begins while the definition before
it runs; the same import with one and eight threads) and
`a_retry_with_workers_gives_the_same_import`.

## The nut's roundings again: concave ends, and regions cut twice (mitcad#6440)

`cli.chamfer_remnants_reported` took 82.9 to 88.5 s in four checks of
24.12.2026 (91.9 and 95.9 s in two others of that day); its target is 62 to
80 s. Two kept `steps.log` of that day (features' 76 and 87 s) give:

| Step | Seconds | What it did |
|---|---|---|
| F173 Fillet33, F223 Fillet37, carried on past concave ends | 10.9 and 12.3 together | 24 ends: 6.7 and 7.7 s for the points past them, 3.9 and 4.3 s for 24 corners cut with the whole body; nothing filled on |
| F150 Fillet5, four tries past the narrow faces | 7.8 and 9.7 | nothing to fill; 5.4 and 6.8 s of it the walls' regions of tries 2 and 4 |
| F224 Chamfer8, the pieces of the end face removed | 3.5 | not changed here; its line now says whether they were defeatured or the bevels mitred |

**The way of concave edges past a chain's end** (`filled_on_past_ends`,
`geometry/src/dressup.cpp`) now looks at the body's part near the ends, as
the way of convex edges does since mitcad#4855:

- Of a body of more than 60 faces a small part is cut out round each end's
  corner, all the parts by one boolean (`BodyPartsNear`; boxes that meet are
  taken as one). The points behind the two faces, the faces that reach into
  the corner, the corner's cut and the slabs behind the faces all work on it.
- The corner is cut a stretch past the end first. That settles the end where
  no air touches its plane, where neither face goes on there, or where the
  air ends well before the stretch does. Where the air goes on, an edge on
  the line or a gap behind a face within the stretch rules the end out.
  Only what is left is cut over the whole run.
- An edge of the body that starts on the edge's line at the end itself rules
  it out before any look at the material: it lies within every run.
- What is put back after the rounding is still cut out of the whole body, so
  that the bodies built are as before.

**The tries past the narrow faces** (`fill_overflow`,
`geometry/src/cutouts.cpp`). That tries 1 and 2 find nothing does not say
that tries 3 and 4 find nothing: with each edge apart the regions are clipped
by other faces, and a far edge that meets one edge counts for another. So
the later tries are not left out; they take what is the same:

- **A region is cut out of the body once** (`OverflowParts::Region`), told by
  its face, the box, the reach, the slab under the face and the sides that
  clip it in whichever order, whichever try or edge asks for it.
- **A wall is continued under the narrow face once** (`OverflowParts::Continued`)
  for the same region and depth.
- **The body's volume and its faces' boxes** are measured by the first try
  only.
- **The faces a region meets** are looked for after the check that the body
  has not fallen apart, which is where both of F150's tries with walls end.

A search's line now splits the regions' time: the body cut with them, and the
walls continued under the face.

**The first round was not enough.** A bundle check with it took 84.5 s (229.5 s
of processor time, against 223 to 249 s in the checks before). Its log said
why, and the second round answers the first two:

| Step | Seconds in that check | Cause, and what was done |
|---|---|---|
| F173, F223, the points past 24 ends | 6.2, and 2.4 for the corners' cuts | the part round each end was a cube 16 times the cleared corner's width across, cut out of the whole body for each end; now a box round the corner's wedge, one boolean for all of them |
| F150, the walls continued under the face | 2.6 in try 2 and 2.5 in try 4 | made again for each try, and the regions of an edge alone listed their sides in the order of addresses, so that a kept one could be missed; now sorted, and the continuation kept |
| F224, the bevels mitred | 3.6 | not changed: the next cause to look at |

**The third round: what the test evaluates.** With the second round
`cli.chamfer_remnants_reported` took 90.4, 93.9 and 92.5 s in three checks (232
to 241 s of processor time), no gain that shows: checks without it on the same
night took 84.4 to 112.0 s. The logs of the runs that held it were overwritten.
In a kept log of a run without it the features take 81.3 s, one after another:

| Components | Seconds | Read by an expectation |
|---|---|---|
| the two with the rounding F150 and the chamfer F224 | 33.5 | yes |
| the one whose geometry they take | 19.6 | no, but needed |
| four others (two nuts, a plug, a tool) | 28.2 | no |

`cli.chamfer_end_wall_reported` and `cli.dressup_blend_remnants_reported` open
earlier states of the same design and evaluate those four components too: all
their fillets and chamfers but the last rounding of one nut (0.3 s). The test
now suppresses the 83 features of the four in its copy of the design, and
fails where it does not find that many. Its expectations are unchanged. The
rounding F173 is one of the 83, so its line is in the other two tests' logs
only; F223's, which goes the same way, stays in this one.

The mitring of F224's bevels is the largest step no log explains (3.0 to 3.9 s).
The chamfer's line now gives the time of each of its steps: the corners'
bevels, their refill, the body's cut, the join, the check and the names.

`cli.f3d_stored_profile_face` is another matter. It took 101 to 111 s in four
checks of the same day and 63 and 66 s in two. The slow logs have 116 searches
past the narrow faces, the fast ones 52. Of the branches in the fast checks,
those of mitcad#6216 and mitcad#6219 are the ones named above that were not on
dev yet.

Tests: `geometry.fillet_filled_past_end` (the volume exact on a body with a
part cut out round the ends, and on a run longer than the stretch; no rounding
looks at more than one end over the whole run), `geometry.overflow_found` (a
region kept fills the same) and the three tests of the nut, their
expectations unchanged.

## One search for the definitions of one body (mitcad#6804)

With the guesses found ahead `cli.f3d_reported_symmetric_extent` still took
257 and 220 s in its first two checks. Both ran on the machine the checks
start from, beside other work (about two processors for the test, 2.9 on the
nodes before), but the import's own work had not become less: 457 and 459 s
of processor time. The trace of the second says what it was, in seconds on
all threads together:

| step | seconds |
|---|---|
| the spaces past the narrow faces looked for (`regions`), 69 searches | 282 |
| the fillet on the bodies filled | 76 |
| the last rounding along one chain, as asked, failing in 5 s or more each time | about 43 |
| Fillet1's results cut out again and named | about 25, in no line of the trace |

Most of the 69 searches were the same few. Fillet5's definitions differ in
some of their edges, but nearly all hold the same group of edges: each worker
looked for the spaces past the same faces of the same body, 17 s of tries, and
failed with the same error.

- **One search for all of them.** `shared_overflow`
  (`geometry/src/overflow_search.hpp`) keeps what `fill_overflow` found by all
  that it asks: the body (`same_in_order`), the edges selected, the distance
  and the way of looking. A worker that needs a search another one is making
  waits for it, and does it itself where that one is stopped
  (`geometry/src/shared_work.hpp`).
- **One failure of the kernel for all of them.** A rounding that failed in a
  contour's own computation was not made again within one fillet
  (mitcad#6069); now not in another fillet of the same body either, by the same
  measure: the contours, their radii and the settings, exactly.

The definitions tried, their order, the bodies built and the errors stay the
same; nothing is searched for more coarsely. At most 256 searches and bodies
of 20000 faces together are kept, the least recently used dropped first.

The trace has a line for the regions cut out again, with the seconds of each
of its steps, and the test prints the processor time and the searches made and
taken.

Tests: `geometry.shared_overflow`, `geometry.fillet_failed_build_left_out`
(the same fillet on a copy of the body).

In the next check the test took 185 s with 309 s of processor time (220 and
457 s before), 34 searches made and 34 taken from them.

- **Where it runs.** All three runs since the test was split were on the check
  machine, the passing ones before all on cluster nodes: the split had made the import
  the setup of a fixture, which the test runner never gives to a node
  (`TestDef::keeps_here`). Beside the check machine's other work imports of
  this kind take 2.3 to 3.1 times their time on a node. The test that opens
  the saved design now comes after the import by `DEPENDS`, and makes the
  import itself where no finished one is there.
- **The faces of a result cut out again, named.** 13.6 s of Fillet1's 48 s in
  that check, by the trace; which measure took them it does not say, the code
  does. A face on none of the known surfaces takes the name of the input face
  that holds most of its points, and for that its full distance to every such
  face was measured: all pairs of edges and faces whose boxes touch, and the
  first rounding, cut by a row of countersinks, has many spline edges. Now
  each face is asked only whether it touches (`within_distance`, which stops at
  the first pair), and a distance is measured only where two faces hold as many
  points. The names are chosen by the same rule.
  `FaceNamer::carry_by_containment` sets the measure of each face up once.

The trace now also says how the naming's time parts, and what the way over the
holes beside the edges spends (12 s of Fillet1 stood in no line there).

Test: `geometry.suite.naming` (faces named by the face they lie in).

## The floor-loop design imported whole: linked curves on edges (mitcad#7459)

`cli.f3d_floor_loop_design_whole.a9e82a9a` took 200 to 210 s in the bundle
checks. It was taken out on 27.12.2026 as a repeat of the design's other
version, whose test `cli.f3d_floor_loop_design_whole.de7b8b9d` runs twice a day
and took 220 to 237 s. In the kept trace of one such run (217 s) the time is:

| Part of the import | Seconds |
|---|---|
| Fillet34, whose definitions fail | 17 |
| the three largest circular patterns | 27 |
| Fillet7 | 8 |
| the search for the edges under linked curves, 25 sketches | 23 |
| the final bodies compared, 8 s of it the trace's cuts | 36 |
| the rest, no step over 7 s | 106 |

The search for the edges under a sketch's linked curves (`linked::chains`) had
two slow steps, both mended with the same edges found:

- **A spline measured against a spline.** Two sketches of a linked gear, each
  with 40 tooth flanks, took 6.6 and 8.1 s. By the code, each of some 500
  points of one spline was looked for along the whole of the other, about four
  times a flank. Now each point is looked for from where the one before it
  lies, and along the whole curve only where that finds none within 1e-6 mm
  (`linked::off_curve`).
- **Every edge's curve found by its name.** A sketch with one to four linked
  curves left, on bodies of 8000 to 11600 edges, took 0.6 to 1.6 s. Now a
  body's curves are read at once (`Kernel::named_edge_curves`,
  `Importer::edge_curves_of_bodies`).

No run has measured the gain yet. The two steps are at most 23 s of the
import, so they do not bring the whole import to 100 s.

Test: `the_distance_of_a_spline_that_turns_back_is_the_whole_curve_s`
(`mitcad-import-replay`); the edges found are checked by the existing tests of
`linked::chains` and by the designs' tests.

## After the last item of a large package (mitcad#6827)

The reported package (34 linked designs) was imported with the command line
on 28.12.2026 in both configurations of *The import's peak memory and the
package's diagnosis runs*. Both ended by themselves, and both lost the
assembly:

| | capped (2 threads, limit 300 s) | default (limit 900 s) |
|---|---|---|
| Time | 2463 s | 2990 s |
| Peak memory | 10.3 GiB, reading the file | 11.2 GiB |
| The file read | at 185 s | at 130 s |
| Try 1 starts | at 355 s | at 562 s |
| Tries | 3 | 3 |
| Items that fell back | 207 | 17 |
| Saved design opened again | 2983 of 2983 bodies, 100 s | 102 s |

The third try brought the stored bodies in without the timeline: 2983 loose
bodies, no component and no occurrence. The causes, each with what it does
now:

- **The steps after the bodies were taken for a hang of the comparison.** The
  try said "the comparison of the final bodies" for everything after its last
  item. What stood still was the bodies' looks: hiding a body or giving it an
  appearance was a command of its own that recomputed the design, up to four
  commands a body for some 3000 bodies, and none of it was progress.
  - The looks of all bodies are one command that recomputes nothing
    (`BodyLooks`, `Document::set_body_looks`), as are the light bulbs
    (`Document::set_features_visible`). Each body is progress.
  - The stages have names of their own (`Progress::DRESSING`,
    `Progress::TURNING`), and the trace has a line after each step.
- **A try given up threw finished work away.** Once the timeline is replayed
  and the bodies are in, the try hands its watchdog a copy of the design
  (`KeepDesign`; the results are shared, not copied), and another one before
  the turn to stand on Z up. A step that does not return costs that step: the
  design comes in as it was kept, in one undo step, and a warning says what
  may be missing. A hang inside the timeline runs the import again as before.
- **One comparison that does not return.** The kernel looks at the seconds of
  a comparison between its steps only. It now runs on a thread of its own
  (`Kernel::compare_shapes`) and is given up 20 s past them; its body is
  reported as not measured. Until then it is progress
  (`Progress::bounded_call`), also under a shorter hang limit and however
  slowly the import's clock moves under a load.
- **The documents took the design's time.** The gap before try 1 was their
  imports; their trace lines named the package's label, so the script left them
  out. They now carry the design's name. The documents get at most half of the
  time left when they start (`ImportDeadline::share`), and theirs in turn half
  of that.
- **Memory low for a hundred items** (`ITEMS_LOW_ON_MEMORY`) ended the walk
  although a hundred sketches can pass between two measurements. The import now
  lets go of what it can once more and waits up to 2 s for the memory to
  recover; recovered, the walk goes on.

What happens once the time limit is over, and its bound:

| Step | Bound |
|---|---|
| The item being tried | ends with the limit, as soon as the kernel stops (`Importer::time_to_try`); a definition that gave the state already may be taken again. Where a definition was cut short, the item's note says "the import's time limit was reached", also when another one after it missed the state, and a try run again does not count the item as failed |
| The last state's bodies built for the items left | on all of the import's threads; their number and size decide |
| The replay's bodies matched with the file's by distance | 30 s, for the last state and again for the stored design; a body not reached is replaced by the file's own |
| The comparison of the final bodies | by volume only |
| Names, appearances, light bulbs | one command each |
| Faces with an appearance of their own looked up | 30 s; those left are listed as gaps |
| The turn to stand on Z up | a recompute of the design, only where the file is modeled otherwise |
| Saving | not part of the import |

So the matching and the faces take 90 s at most together. The bodies built and
the turn have no limit, as the design would be incomplete without them; both
show progress. The package has not been imported with these changes yet.

`tools/cli/f3d-reported-package-memory.py` said "ok" for both runs. It now
fails when the opened design comes in without its timeline.

Tests: `core/import/src/tests/closing_stages_6827_tests.rs` (as many
recomputes for twelve bodies' looks as for two, the item ended with the limit,
memory that recovers late), `core.f3d_import` (`dressing`: one try and the
features kept; a comparison that does not return, given up alone with
`MITCAD_TEST_COMPARE_LIMIT=1` in place of its own seconds and 20 s), and
`mitcad-import-base`'s tests of the share and of a call with its own limit.
