#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The checks before a commit, in the Linux build environment (run from any
# directory; it works in the checkout it belongs to): configure and build
# with the dev preset, cargo fmt and clippy, the dependency check, the
# user guide's table of contents (tools/check-guide-contents.py), on a
# host newer than the Linux release's build root the changed C++ files
# compiled with the root's older GCC (tools/check-root-compile.py), ctest,
# the ctests, the corpus tests and the UI tests (tools/ui-*-test.sh) whose
# sources changed, several at once.
#
# Two depths. By default (development, before a merge to main) the check
# is scoped to the change: a test runs only when what it depends on
# differs from every run in which it passed on this machine, a few long
# tests that seldom catch anything (FULL_ONLY in tools/ctest-fingerprints.py)
# are left out, and a UI test depends only on the areas it declares (the
# smoke set, UI_SMOKE, on everything the application is built from), so
# that now and then a fault slips through to the full check. --full runs
# everything: every ctest, the corpus and every UI test. Use it before a
# release build.
#
# Every step's time and result go to build/dev/check-timings.tsv (step,
# seconds, result; also appended to check-timings-history.tsv with the
# run's start, the rows of single ctests and corpus tests too) and are printed as a table at the end, so that each run
# measures itself; the steps' output is in build/dev/check-logs/. The exit
# status is 0 only if every step passed.
#
# Usage: tools/check-all.sh [--full] [--ui-jobs N] [--ui-retry-jobs N] [--ui auto|all]
#          [--ctest auto|all] [--ctest-jobs N] [--testrun auto|off]
#          [--corpus auto|always|never] [--corpus-tests N] [--corpus-jobs N]
#          [--memory SIZE|auto] [--overlap auto|off] [--node-steps auto|off] [--fresh] [--only STEP,...]
#          [--release-passed DIR --release-tag X.Y.Z-rcN [--all-geometry]]
#          [--extra-slow | --only-extra-slow]
#   --full          the full check, before a release build: --ctest all,
#                   --corpus always, --ui all (--release is the same), and
#                   at the end each fuzz target of core/fuzz for 60 s
#                   ($MITCAD_FUZZ_SECONDS) when cargo-fuzz and a nightly
#                   toolchain are installed (skipped with a note
#                   otherwise; mitcad#939).
#   --ui-jobs N     UI tests at once (default $MITCAD_UI_JOBS, else 4). The
#                   longest ones start first, by their last times in the
#                   history. With cluster nodes (MITCAD_CLUSTER with its
#                   switch on, mitcad#2843; tools/testrun/README.md "Cluster
#                   nodes") N at once on each host: the nodes first, the one
#                   with the fewest UI tests running first, then this
#                   machine (MITCAD_CLUSTER_LOCAL_FIRST=1: this machine
#                   first), each test on a node's own Xvfb display; a test
#                   whose node is lost runs again here, once, and that node
#                   takes no more tests. A test sensitive to load (a learnt
#                   room below the cap, or running again after failing
#                   among the others) runs only here (mitcad#2886); through
#                   the cluster's test queue only a rerun does, and a test
#                   with a room below the cap goes to a node that then
#                   holds at most its room of UI tests (mitcad#2953). A
#                   test with a room of 0 runs first, on a node with no
#                   other UI test, and none joins it there; through the
#                   queue a node is held for it while it waits, and only
#                   without a node it runs here (mitcad#2965). A test with
#                   the header line "# check-all alone: <why>" (W-141: its
#                   pass depends on times it measures) has a room of 0
#                   whatever its runs taught, and through the queue nothing
#                   else at all runs on its host meanwhile. A test with
#                   the header line "# check-all here only: <why>" runs
#                   only here, never on a node (mitcad#5171: a graphics
#                   card's driver and a compositor only this machine has);
#                   a test that exits 77 could not run and is "skipped",
#                   its last "skipped: …" line saying why. The app runs without gdb (UI_GDB=0, its own
#                   crash handler logs the stack); a test that crashed runs
#                   once more under gdb (UI_GDB=1) for gdb's backtrace, as
#                   ui-<name>.gdb.log, and stays failed whatever that run
#                   gives: after the UI rounds, only the first test of each
#                   crash (its crash report's first frames), at most
#                   $MITCAD_UI_GDB_RERUNS (default 3) in all; the gdb log of
#                   a test that did not run again says why.
#   --ui-retry-jobs N
#                   the UI tests that failed among the others run again
#                   after them (and after ui-compute), N at once (default
#                   $MITCAD_UI_RETRY_JOBS, else 3; 1: one at a time),
#                   longest first, each with fewer other UI tests beside
#                   it than its failure had (none when that had none) and
#                   within its room (mitcad#2177), on this machine also with
#                   cluster nodes: a rerun is sensitive to load (mitcad#2886;
#                   mitcad#2870 ran each alone on an idle node).
#   --ui MODE       "all", or "auto" (default): a UI test runs only when the
#                   files it depends on differ from every run in which it
#                   passed on this machine (kept in
#                   ~/.cache/mitcad/ui-passed/<name>): the areas it
#                   declares in header lines "# check-all sources:
#                   <path>..." (several such lines add up: the parts of
#                   app/ and core/ it exercises, tools/cli when it makes
#                   designs with mitcad-cli, ...; a declared tools/cli
#                   counts only the program's own files and build lines
#                   and the fixtures of tools/cli/tests/ that UI material
#                   names, not the ctests' scripts and fixtures; a declared
#                   app/framework/TestDriver.cpp counts TestDriver.cpp and
#                   the driver's area files whose steps the test's scripts
#                   use, mitcad#2173), the build
#                   files and options (UI_BASE, without the Windows and
#                   macOS UI tests' registrations in cmake/ui-tests/ and
#                   the OCCT port's patches that change only its modelling,
#                   which count for the smoke set and the tests that
#                   declare geometry, mitcad#2136), its script and the test library
#                   (UI_LIBRARY: the top-level code of tools/ui-test-lib.sh
#                   and the functions the test calls, tools/ui-test-deps.py,
#                   mitcad#2173), and the main window's layout as the
#                   built application lays it out (tools/ui-layout.sh:
#                   the window's size, where its bars, docks and view
#                   are), so that a change of the window reruns every UI
#                   test; when the layout cannot be read, none is
#                   skipped. The smoke set (UI_SMOKE) depends on
#                   everything the application is built from (UI_COMMON)
#                   besides, so a change anywhere in app/, core/ or
#                   geometry/ runs at least it. A test named in --only
#                   always runs.
#   --ctest MODE    "all", or "auto" (default): a ctest runs only when its
#                   fingerprint differs from every run in which it passed
#                   on this machine (~/.cache/mitcad/ctest-passed/<name>):
#                   what its command runs and names, the targets and crates
#                   they are built from, the build files, the compiler and
#                   the options, found from the build itself
#                   (tools/ctest-fingerprints.py says how). Its FULL_ONLY
#                   tests run only with "all". --only ctest:<name> runs that
#                   test whatever changed (with "ctest" also the others
#                   that changed).
#   --extra-slow, --only-extra-slow
#                   the ctests labelled extra-slow (mitcad#5264), which
#                   every check leaves out, scoped, --full, --fresh and a
#                   release's alike (a scoped check that would run one by
#                   its changed sources says so in one line, "left out:
#                   extra-slow ..."): --extra-slow plans them as the other
#                   tests (run when changed, every one with --full);
#                   --only-extra-slow runs only them, whatever changed, and
#                   without --only only the configure, build and ctest
#                   steps. Both pass through to the test runner
#                   (mitcad-testrun --extra-slow, --only-extra-slow), and
#                   ctest -j without it gets -LE extra-slow or -L
#                   extra-slow. --only ctest:<name> runs a named one too.
#   --categories LIST
#                   only the tests of these categories (mitcad#4909;
#                   comma-separated: bundle, twice-daily), for the ctests
#                   and the UI tests alike, before --ctest and --ui ask
#                   their mode (so --ctest all --ui all --categories
#                   twice-daily runs exactly that category). A test's
#                   category is its line in tools/test-categories.tsv as
#                   $MITCAD_TEST_CATEGORIES_REF (default origin/dev) has
#                   it, never the checked tree's own (a branch does not
#                   move its own test), or $MITCAD_TEST_CATEGORIES_FILE
#                   (a tree without git); a test without a line of its
#                   own follows the longest "<beginning>*" line that fits
#                   its name ("*" is the default), else it is in "bundle",
#                   and without any file a run without
#                   "bundle" is refused. A test of another category still runs when
#                   it is named in --only or when the checked tree changes
#                   its own files against that ref (a ctest: the files its
#                   command names, its registration, the sources its own
#                   registration file adds, the crate whose tests it runs;
#                   a UI test: its script,
#                   tools/ui-scripts/<name>.* and the files there that it
#                   runs and no UI test has the name of). When the checked tree
#                   changes tools/test-categories.tsv itself, the tests of
#                   its added and removed lines are not left out either;
#                   every category runs when it changes a numbered group's declaration,
#                   a beginning of names, the default or
#                   a line that does not parse. The log says which file it read
#                   ("== categories: ...") and what it left out. Not with
#                   --full (the full and release checks run every
#                   category); the corpus group has no category.
#   --ctest-jobs N  the most ctests at once (default: the test runner
#                   decides by memory and CPU; ctest -j without it: the
#                   cores / 4).
#   --testrun MODE  "auto" (default, $MITCAD_TESTRUN): the ctests and the
#                   corpus group run through the test runner
#                   build/dev/core/mitcad-testrun --schedule (tools/testrun,
#                   mitcad#790) when it is built: each test in a systemd
#                   scope of its own, as many at once as the memory budget
#                   (85 % of the check's limit, or of what a slice above it
#                   allows) and a CPU gate allow, the longest first,
#                   chronic failures early, the test at the head of the
#                   longest chain (the cargo test build) with the first
#                   claim on the memory that comes free (mitcad#2177);
#                   its report, results and each
#                   test's log in build/dev/testrun/<step>/, its profiles in
#                   ~/.mitcad/test-profiles.json. "off", or when it is not
#                   built or does not finish: ctest -j in a test slot.
#   --corpus MODE   the corpus group: f3d.corpus*, f3d.models_loft (the
#                   reference models replayed), freecad.corpus*,
#                   ipt.corpus, iam.corpus*, ifc.corpus and
#                   solidcraft.corpus, after
#                   ctest's other tests, several at once, each importing
#                   several files at once in child processes (mitcad#70).
#                   "always", "never",
#                   or "auto" (default): only when the files they depend on
#                   (CORPUS_SOURCES below: the import, the readers, the
#                   geometry, the bridge's kernel and import files and how
#                   they are built, and the resolved dependencies of the
#                   import's crates, CORPUS_CRATES) or the corpora differ
#                   from every corpus run that passed on this machine,
#                   which are kept in ~/.cache/mitcad/corpus-passed.
#                   Markdown documents count for neither fingerprint.
#   --corpus-tests N, --corpus-jobs N
#                   corpus tests at once (ctest -j) and the files each
#                   imports at once (MITCAD_CORPUS_JOBS). By default, with
#                   the test runner, the runner gives each corpus test
#                   (also those of the ctest step, rvt.corpus and
#                   dwg.corpus, mitcad#875) its
#                   files at once from its profile (mitcad-testrun
#                   --corpus-children, mitcad#832): every run records each
#                   file's time and peak in its child process, and the
#                   next run starts the longest files first and shares
#                   the machine's cores and the run's memory budget among
#                   the corpus tests by their work, a long test more
#                   children, a short one fewer, so that they end at about
#                   the same time; a child's memory limit is twice its
#                   test's largest peak of a file, never below
#                   CORPUS_MEMORY. A test without that history yet (and
#                   every test with --corpus-jobs, or without the runner)
#                   takes the fixed plan: all the children together as
#                   many as the memory limit allows, CORPUS_MEMORY (1536M)
#                   each (MITCAD_CORPUS_MEMORY: the memory a child may
#                   commit), with 1G left for the rest, and at most the
#                   cores / the test slots, about the square root of that
#                   many tests at once (with the runner the tests at once
#                   only with --corpus-tests). A child runs at most
#                   CORPUS_TIMEOUT (300 s, MITCAD_CORPUS_TIMEOUT; times
#                   MITCAD_TEST_TIME_SCALE). On a cluster node the corpus
#                   step needs its tests' need on one host available
#                   beside the node's reserve (mitcad-testrun
#                   --memory-need by the nodes' profiles, else 10G;
#                   MITCAD_CORPUS_NODE_LEAST to fix it) and its runner
#                   keeps a reserve of 2G there (MITCAD_CORPUS_NODE_RESERVE,
#                   mitcad#4615); through the cluster's test queue a node
#                   is held for it until one has that room, and it waits
#                   for one up to 300 s before it runs here
#                   (MITCAD_CORPUS_NODE_WAIT, mitcad#4759). Its need and
#                   its run there read this machine's profiles beside the
#                   nodes', the newer runs and files of the two counting
#                   (mitcad-testrun --profiles-also, mitcad#4759). With a
#                   runner that has --node-only, the step's runner runs
#                   here and each corpus test waits for a node of its own
#                   through the queue up to that time instead, so that they
#                   spread over the nodes (mitcad#4802;
#                   MITCAD_CORPUS_SPREAD=0: the whole step on one node).
#   --memory SIZE   the memory the whole run may use (default
#                   $MITCAD_CHECK_MEMORY, else "auto"; "none": no limit), in
#                   a systemd slice of its own (MemoryMax, no swap) beneath
#                   the caller's slice, the test runner's per-test scopes
#                   in it too: what needs more is killed, not the
#                   machine's other work (without busctl: a scope).
#                   "auto" (mitcad#872): on bare metal a budget from the
#                   free memory: the test runner (--memory-budget free) and
#                   the corpus tests' children (MITCAD_CORPUS_RESERVE) start
#                   a test or a child only while the memory available
#                   (MemAvailable, or less where a slice above is nearer
#                   its limit, the jobs slice among them) exceeds a reserve
#                   for the desktop and the other jobs by what it is
#                   predicted to take, read again before each start, so
#                   that the check backs off while another job (an agent's
#                   build) runs and takes the room when it ends; the slice's
#                   limit is then the machine's memory less the reserve.
#                   The reserve: $MITCAD_CHECK_RESERVE, else the larger of
#                   4G and a tenth of the memory. In a virtual machine
#                   (systemd-detect-virt --vm, WSL, the hypervisor flag in
#                   /proc/cpuinfo), whose free memory can read low (dynamic
#                   memory, ballooning), "auto" is the fixed 12G as before.
#                   "dynamic": the budget from the free memory as on bare
#                   metal, also in a virtual machine whose memory is fixed
#                   (no ballooning, no dynamic memory).
#                   The run's first lines say which applied.
#   --overlap MODE  "auto" (default, $MITCAD_CHECK_OVERLAP) or "off": with
#                   "auto" the lint steps (fmt, clippy, deps, guide,
#                   root-compile) run
#                   beside the ctest step and the corpus step beside the UI
#                   tests (the UI tests run alone again only after the corpus
#                   step),
#                   each group in the background with its output printed
#                   when it ends (check-logs/<group>.out), when the test
#                   runner runs the tests; "off": one step after another.
#                   With "auto" too (mitcad#2886, tools/check-step-order.sh
#                   gives the order): the crates' test build, the ctests
#                   core.cargo_build and core.cargo_build_release when the
#                   ctest plan runs them, starts beside the build step
#                   (group cargo-tests: it needs only the configure; its own
#                   cargo jobs, cargo_jobs_default with the reserve left to
#                   the machine and a job per 7 GiB, and in the check's
#                   slice its own memory limit), so that the ctest step's
#                   build finds it done: the ctest step starts its own
#                   core.cargo_build only once the group has ended (the
#                   runner holds it, --built-beside-phase, and predicts it
#                   light, --built-beside; mitcad#3025); a failure there is
#                   reported by the ctest step's row, which builds again. Its
#                   own row "cargo-tests build: peak …, working set …; built
#                   … of … own units, … of … dependencies" gives the build's
#                   time, in its scope its memory, and what it compiled
#                   (tools/scope-memory.sh, mitcad#3010). With
#                   cluster nodes that take work and UI tests to run, the
#                   UI tests run beside the ctest step (group ctest-corpus:
#                   the ctest step, then the corpus step, in the
#                   background): from the end of the build on half of the
#                   nodes (MITCAD_UI_BESIDE_NODES), which the test runner's
#                   runs of the group leave out (--no-node), so that no
#                   test with a time limit shares a node with them; on
#                   this machine once the ctest step has ended, on the
#                   other nodes once the group has; ui-compute
#                   and the tests that run again wait for the group and
#                   run alone as before. Without nodes the ctest step runs
#                   first and the UI tests after it, as before: this
#                   machine alone would be oversubscribed.
#   --queue MODE    "auto" (default, $MITCAD_CHECK_QUEUE) or "off": with
#                   "auto", the overlap and the cluster's test queue
#                   answering (mitcad-testrun --serve, a user service on
#                   this machine; mitcad#2906, tools/testrun/README.md "One
#                   queue for the cluster"), the ctest step starts right
#                   after the configure, beside the build step (mitcad#2964,
#                   group ctest-corpus; the test runner's own target is
#                   built first, check-logs/build-runner.log): each crate's
#                   tests start on the nodes as soon as the crates' test
#                   build beside has linked the crate's test binaries (a
#                   crate that does not link the C++ bridge, no variable of
#                   the test naming the build folder), and every other test
#                   waits for the build step to pass (mitcad-testrun
#                   --build-gate check-logs/build.phase); a failed build
#                   stops them and ends the run as before. A release gate
#                   (--release-passed) starts the ctest step after the build.
#                   The corpus step and the UI tests start after the build,
#                   and the queue places the entries of all three over every
#                   check that runs, the older check's first, on the nodes
#                   and this machine by the runner's rules (no split of the
#                   nodes); ui-compute and the UI tests that run again keep
#                   their order, alone after the others. The steps' rows,
#                   logs and results are as without the queue. "off", or
#                   no queue answering: each step schedules its own tests
#                   as before, the ctest step after the build.
#   --node-steps MODE
#                   "auto" (default, $MITCAD_CHECK_NODE_STEPS) or "off":
#                   with "auto" and the cluster switched on (MITCAD_CLUSTER
#                   with its file "enabled"; tools/testrun/README.md "A
#                   check's heavy steps on nodes", mitcad#2995) the heavy
#                   steps run on the cluster's nodes, each on a free node
#                   of its own (mitcad-testrun --step-on-node: the least
#                   loaded node with at least 13G available and no other
#                   step on it, a lock per node in the cluster's folder),
#                   in this folder over the shared file system with this
#                   environment (distcc's hosts with the node itself as
#                   localhost, ccache's folder and size as here, cargo's
#                   jobs within the step's memory limit there), in a
#                   systemd scope with a memory limit on the node: the
#                   build step (after the configure and vcpkg's install
#                   here; the test runner's own target is built here first,
#                   check-logs/build-runner.log, unless a pinned pipeline's
#                   MITCAD_TESTRUN_BIN names one), clippy of the lint
#                   steps (unless MITCAD_NODE_STEP takes it, below), the
#                   crates' test build beside the build step
#                   (core.cargo_build and core.cargo_build_release; with a
#                   caller's MITCAD_PIPELINE_PHASE, below, it asks for a node
#                   for as long as the build step runs, then compiles here at
#                   the compile gate's check priority; their
#                   tests run through the test runner as before) and the
#                   corpus run (its runner on the node runs the corpus
#                   tests there, without the queue and the other nodes,
#                   with the nodes' profiles, MITCAD_NODE_TEST_PROFILES,
#                   else state/node-test-profiles.json in the cluster's
#                   folder, started from this machine's). The other steps,
#                   the ctest step, the UI tests, fmt, deps, guide and
#                   root-compile, stay here. The steps' logs, status files
#                   and rows are where they were. Without the cluster, when
#                   no node takes a step, or when its node is lost (ssh
#                   255, no answer) or kills it for memory, the step runs
#                   here as before, and the run's output says why.
#   --fresh        configure from scratch (cmake --fresh: a new CMake
#                   cache; the objects, cargo's builds and vcpkg_installed
#                   stay), when a cached value has to be found again: an
#                   option's or cache variable's default, a find_* result,
#                   the compiler or toolchain. Not for a changed vcpkg port
#                   (OCCT's patches): every configure runs vcpkg's install,
#                   which rebuilds a changed port, and a change in a port's
#                   folder makes the build configure again (mitcad#2134).
#   --ports-cached  the configure builds no vcpkg port: it takes only
#                   installed ports and those in vcpkg's binary cache, and
#                   fails when one is in neither. For a caller that
#                   configures before it takes its build lock (--only
#                   configure --ports-cached): it compiles nothing.
#   --configured    the configure step is not run when a run with these
#                   sources has configured this build already (check-logs/
#                   configured names its commit); its row is then "skipped".
#                   Else it runs as always.
#   --only STEPS    only these steps: configure, build, fmt, clippy, deps,
#                   guide, root-compile, ctest, corpus, ui, fuzz (with
#                   --full), or single UI
#                   tests (ui-sketch) or ctests (ctest:core.model).
#   --release-passed DIR, --release-tag X.Y.Z-rcN, --all-geometry
#                   with --full, the Linux release gate's (release/
#                   build-linux.sh, mitcad#1822): the ctest step's test
#                   runner skips a geometry* ctest whose fingerprint passed
#                   in an earlier release gate on this platform (kept in
#                   DIR/linux/<test>), keeps this run's passes with the
#                   release's name and lists the skipped tests in
#                   build/dev/testrun/ctest/release-skipped.tsv (each a
#                   skipped ctest:<name> row); --all-geometry runs them
#                   all (tools/testrun/README.md, "Release fingerprints").
#                   Development checks never give them.
#   --dry-run       builds and runs nothing: lists the ctests, the corpus
#                   and the UI tests that would run for the working tree as
#                   it is (against the last configure's targets), and why.
#   --no-test-drop  drops no test although MITCAD_TEST_DROP_FILE names a list
#                   (below); the log says so.
#
# Dropped tests (docs/development.md, "Dropped tests"): MITCAD_TEST_DROP_FILE
# names a list of tests the check pipeline drops from every check at once, a
# line per test: name, ticket, since (epoch), dev's commit at the drop, group,
# lead or member, proven (0 or <epoch>:<log>), reason, tab-separated. The list
# is read again at each point that selects tests (the ctest plan, the corpus
# step, the UI plan), so that a drop reaches checks already running. A dropped
# test does not run ("skip ... dropped mitcad#N" in the ctest plan, a skipped
# row), also when --only names it, and with a dropped fixture setup no test that
# needs it runs; the lead of a group whose ticket's fix this
# tree carries (a merge of fix-N, fix-N-*, intake-N-* or intake-red-N-* not on
# origin/dev, origin/features or origin/main) runs forced, as if named in
# --only, and prints "== test drop: <lead> ran: ok|FAIL|not run (...)"; the
# group's other tests return once the lead has passed so (proven). Without the
# variable nothing is dropped (the release, the idle dev check).
#
# A UI test that fails keeps the application's log as ui-<name>.app.log
# beside its own; when it runs again, both are renamed *.failed.log and
# *.failed.app.log first (run_ui).
#
# The passes of the ctests, the corpus and the UI tests are kept only from
# runs that built (the build step ran), so that a test of an older build
# does not count for newer sources. The tests left out appear as "skipped"
# rows of the table (a ctest's indented, as ctest:<name>).
#
# The UI tests, and the ctests and the corpus group when they run without
# the test runner (ctest -j), hold one of two test slots, files that
# flock(1) locks ($MITCAD_TEST_LOCK, default ~/.mitcad-test.lock, and
# $MITCAD_TEST_LOCK.2; $MITCAD_TEST_SLOTS of them), so that at most two
# checks on one machine test at the same time, each within its memory;
# "flock ~/.mitcad-test.lock <command>" takes the first slot. The runner
# needs no slot: it fits its tests into the memory that is left. Building and
# lint take none; unless set, they use half the cores
# (CMAKE_BUILD_PARALLEL_LEVEL, CARGO_BUILD_JOBS; cargo at most 8 jobs and
# one per 3 GiB of the memory available, mitcad#2844). tools/ui-compute-test.sh
# runs alone after the other UI tests: it fails intermittently under load
# (mitcad#8). A UI test that fails among the others without crashing runs
# once more after them, with fewer UI tests beside it (--ui-retry-jobs); a
# pass then shows as "ok-again" and counts (mitcad#657: tests that count
# events in a wall-clock window miss under load), a second failure fails
# the check.
#
# The check pipeline of a machine with a cluster (2.12.2026), all through
# the environment, so that nothing here names a machine's paths; each part
# prints its own "== pipeline: <part> ..." line, so that a failure points at
# its part:
#   MITCAD_CHECK_TREE     the checkout to check (default: this script's own)
#   MITCAD_TESTRUN_BIN    the test runner to use (default: the build's)
#   MITCAD_COMPILE_GATE   a gate every compile takes memory tokens from
#                         before it starts (`<gate> --budget` prints its
#                         budget in MiB): RUSTC_WRAPPER of every cargo here
#                         (a RUSTC_WRAPPER set before goes on as
#                         MITCAD_GATE_CHAIN), and the configure's C++
#                         compile and link launchers (CMakeLists.txt); cargo
#                         then runs half the cores' jobs, the gate keeps the
#                         memory
#   MITCAD_RUSTC_GATE     a gate for Rust only: RUSTC_WRAPPER is this one
#                         instead, while MITCAD_COMPILE_GATE answers; the
#                         budget and the C++ launchers stay that one's, so no
#                         C++ step of a warm build folder starts again. Not
#                         an executable file: rustc goes through
#                         MITCAD_COMPILE_GATE, and a line says so
#   MITCAD_PIPELINE_PHASE the phase file (default check-logs/pipeline.phase),
#                         a line "<MITCAD_PIPELINE_ID> <phase>" each:
#                         links-done (the build step passed), rust-done (the
#                         crates' test build beside it ended, or none ran),
#                         rust-on-node (that build placed on a cluster node),
#                         rust-later (no node took it by the build step's
#                         end), compile-done (links-done and one of the three
#                         rust-*: no more compiles of this check here but
#                         clippy's, which the gate or a node takes, and the
#                         crates' test build after rust-later or a lost node,
#                         or one of the ctest step's own, at the gate's check
#                         priority), build-failed; the caller frees its build
#                         lock on compile-done or build-failed. The line "==
#                         pipeline: crates' tests: ..." at the end says where
#                         they compiled, how long they waited for a node and
#                         when compile-done came
#   MITCAD_NODE_STEP      a script that runs a command string on a cluster
#                         node ([--tree DIR] [--wait-min M] [--gate-mib N]
#                         [--fallback CMD] CMD); clippy runs through it
#   MITCAD_BUILD_ROOM     a command that says whether this machine has the
#                         memory for the build step now: exit 0, the step runs
#                         here, 1, a cluster node is asked first; its first
#                         line is the reason. Without it a node is asked first.
#                         The line "== pipeline: build step: ..." says where the
#                         step ran, its time and what it compiled
#   MITCAD_CXX_LINKER     mold: the C++ programs link with mold (CMakeLists.txt)
#   MITCAD_CRASH_GDB_GATE a command that books the memory of the gdb that
#                         reads a crashed test's core dump, or refuses it (the
#                         test runner calls it, tools/testrun/README.md "The
#                         memory of a crash's backtrace"); without it no
#                         cluster node reads a full backtrace
# Without --full, no documentation test runs (mitcad#3884:
# MITCAD_DOCTEST_PACKAGES=none, core/cargo-tests.cmake's doc mode); --full
# runs them for every crate.
#
# On a slower machine, MITCAD_TEST_TIME_SCALE (a whole number from 1 to
# 100, default 1; e.g. 3) makes every time limit that many times as long
# (mitcad#2683, tools/test-time-scale.sh): the ctests' timeouts (when the
# configure step configures the build), the corpus children's limit, the UI
# tests' UI_TIMEOUT (1800 s) and the tests that check their own speed. The
# log's head names the factor when it is not 1.
set -uo pipefail
# Never a test on the desktop: since mitcad#2031 the app picks Wayland when
# WAYLAND_DISPLAY is set, ahead of the Xvfb display a test gives it.
unset WAYLAND_DISPLAY

# PIPE: the checkout this script and its pipeline helpers (check-step-order.sh,
# test-time-scale.sh, the test runner with MITCAD_TESTRUN_BIN) come from;
# ROOT: the checkout it checks, the same one unless MITCAD_CHECK_TREE names
# another (2.12.2026, check pipeline plan G6: a machine's check slots run a
# pinned pipeline, so that a bundle that changes the pipeline is tested by
# its own tools tests, not executed as the pipeline that checks it; the
# release keeps the tree's own script).
PIPE=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
ROOT=$(cd "${MITCAD_CHECK_TREE:-$PIPE}" && pwd) || exit 2
export MITCAD_CHECK_TREE=$ROOT
SELF=$PIPE/tools/check-all.sh
cd "$ROOT" || exit 2
BUILD=$ROOT/build/dev
LOGS=$BUILD/check-logs
# Where the command walk hands over a lookup list it wrote (mitcad#3036): in
# MITCAD_UI_LOG_DIR, the log folder every UI test gets.
LOOKUPS_CHANGED=$LOGS/ui-command-walk.lookups-changed
TIMINGS=$BUILD/check-timings.tsv
HISTORY=$BUILD/check-timings-history.tsv
LOCK=${MITCAD_TEST_LOCK:-$HOME/.mitcad-test.lock}
SLOTS=${MITCAD_TEST_SLOTS:-2}
UI_TIMEOUT=${UI_TIMEOUT:-1800}
# The corpus group's tests, and what they depend on besides the corpora:
# the readers and the import, the bridges' kernel and import crates
# (mitcad#6633), the geometry, mitcad-cli's imports (import.cpp, not
# main.cpp), how they are built, and the import's crates' resolved
# dependencies (cargo tree; not Cargo.toml and Cargo.lock, which change for
# crates of other parts too).
# The OCCT port counts, its docs (third_party/vcpkg-ports/README.md, docs/)
# do not (mitcad#794).
CORPUS_TESTS='^(f3d\.corpus|f3d\.models_loft$|freecad\.corpus|ipt\.corpus$|iam\.corpus|ifc\.corpus$|solidcraft\.corpus$)'
CORPUS_SOURCES=(core/f3d core/import core/freecad core/zip core/ipt core/tests
  core/ffi-kernel/src core/ffi-imports/src core/cpp core/CMakeLists.txt geometry tools/cli/import.cpp tools/cli/import.hpp
  tools/cli/CMakeLists.txt tools/cli/fcstd-corpus.cmake tools/cli/ipt-corpus.cmake tools/cli/iam-corpus.cmake
  CMakeLists.txt rust-toolchain.toml vcpkg.json third_party/vcpkg-ports/opencascade)
# The IFC import (mitcad#273).
CORPUS_SOURCES+=(core/ifc tools/cli/ifc-corpus.cmake)
# The vector helpers the readers and the import use (mitcad#582).
CORPUS_SOURCES+=(core/vec3)
# Single .f3d designs checked item by item (mitcad#311), one row file each
# in tools/cli/f3d-designs/ (mitcad#4252): a design's row added, changed or
# removed runs the corpus group.
CORPUS_SOURCES+=(tools/cli/f3d-designs.cmake tools/cli/f3d-designs tools/cli/f3d-design-rows.cmake)
# The .solidcraft import (mitcad#450).
CORPUS_SOURCES+=(core/solidcraft third_party/solidcraft tools/cli/solidcraft-corpus.cmake)
# The crates split off the .f3d reader (mitcad#776).
CORPUS_SOURCES+=(core/dump core/asm core/f3d-names core/f3d-file core/f3d-design)
CORPUS_CRATES=(mitcad-import mitcad-f3d mitcad-freecad mitcad-ipt mitcad-zip mitcad-ifc mitcad-solidcraft)
CORPUS_CRATES+=(mitcad-dump mitcad-asm mitcad-f3d-names mitcad-f3d-file mitcad-f3d-design)
# The design segment's decoding split off mitcad-f3d-design (mitcad#779).
CORPUS_SOURCES+=(core/f3d-decode)
CORPUS_CRATES+=(mitcad-f3d-decode)
# The steps and the stop of a long read, in every reader (mitcad#6090).
CORPUS_SOURCES+=(core/reading)
# The imports' crates split from mitcad-import (mitcad#775).
CORPUS_SOURCES+=(core/import-base core/import-ifc core/import-rvt core/import-fcstd)
CORPUS_CRATES+=(mitcad-import-base mitcad-import-ifc mitcad-import-rvt mitcad-import-fcstd)
# The crates split from the dump replay (mitcad#785).
CORPUS_SOURCES+=(core/import-solidcraft core/import-replay core/import-joints core/import-sheet
  core/import-primitives)
CORPUS_CRATES+=(mitcad-import-solidcraft mitcad-import-replay mitcad-import-joints mitcad-import-sheet
  mitcad-import-primitives)
# The appearances family above the replay's core (mitcad#791).
CORPUS_SOURCES+=(core/import-appearances)
CORPUS_CRATES+=(mitcad-import-appearances)
# The corpora's lab queues, read by the corpus tests, and the FreeCAD designs
# (mitcad#2739).
CORPUS_SOURCES+=(tools/cli/lab-queue.cmake tools/cli/fcstd-designs.cmake)
# Every input of a corpus test counts (mitcad#5134): each script that
# registers or runs a test of CORPUS_TESTS and each file it reads belongs
# here, and each folder of designs it reads in corpus_folders. Besides the
# ones above: f3d.corpus_parameters' script, iam.corpus_reorient.*'s, the
# reference models' scripts freecad.corpus reads ("# Mitcad expects" lines),
# and the time scale the corpus runner (core/tests/parallel_runs.cpp) and
# every corpus test's TIMEOUT are scaled by.
CORPUS_SOURCES+=(tools/cli/f3d-parameters.cmake tools/cli/reorient-corpus.cmake tools/freecad-export/models
  tools/test-bundle/test_time_scale.hpp cmake/TestTimeScale.cmake)
CORPUS_PASSED=${XDG_CACHE_HOME:-$HOME/.cache}/mitcad/corpus-passed
# The build files every UI test depends on, what the application is built
# from (which the smoke set depends on), the smoke set, and the test
# library every UI test uses. Their Markdown documents (the READMEs, the
# OCCT port's README and its patch tests' documents) and the OCCT port
# patches' descriptions do not count (files_digest, mitcad#794 and
# mitcad#4804): a change of documents only selects no UI test.
UI_BASE=(third_party CMakeLists.txt CMakePresets.json cmake triplets rust-toolchain.toml vcpkg.json)
UI_COMMON=(app geometry core)
UI_SMOKE=(smoke workflow command file)
UI_LIBRARY=(tools/ui-test-lib.sh tools/ui-image-stats.py tools/xwd2png.py tools/ui-visible-text-allow.txt)
UI_PASSED=${XDG_CACHE_HOME:-$HOME/.cache}/mitcad/ui-passed
# Narrower UI fingerprints (mitcad#2136). What under UI_BASE no Linux UI
# test depends on: the Windows and macOS UI tests' registrations, which
# cmake/MesaRuntime.cmake includes only on Windows and cmake/MacUiTests.cmake
# only on macOS, and the shared ones (cmake/ui-tests/shared/), whose Linux
# tests are ctests with fingerprints of their own. The OCCT port, whose
# patches that change only OCCT's modelling (ui_occt_modelling) count like
# geometry/ rather than as the base.
# A declared tools/cli is narrowed to what the UI tests use of it
# (ui_cli_fingerprint).
UI_BASE_OTHER_PLATFORMS=cmake/ui-tests
UI_OCCT_PORT=third_party/vcpkg-ports/opencascade
# What a test uses of the test library and of the UI test driver
# (mitcad#2173, tools/ui-test-deps.py): the library's top-level code and the
# functions the test calls, and for a declared UI_DRIVER the driver's core
# and the area files whose steps its scripts use. When the helper fails, the
# whole library and every file of the driver count (UI_DRIVER_ALL).
UI_DRIVER=app/framework/TestDriver.cpp
UI_DRIVER_ALL=(app/framework/TestDriver.cpp app/framework/TestDriver.hpp app/framework/TestDriverSupport.hpp
  app/framework/TestDriver?*.cpp)
CTEST_PASSED=${XDG_CACHE_HOME:-$HOME/.cache}/mitcad/ctest-passed
# The memory a corpus test's child may commit, and its time.
CORPUS_MEMORY=${MITCAD_CORPUS_MEMORY:-1536M}
CORPUS_TIMEOUT=${MITCAD_CORPUS_TIMEOUT:-300}
# The corpus step on a cluster node (mitcad#4615): the memory a node must
# have available to take it, and the reserve its runner keeps there. The
# nodes' profiles of 13.12.2026: the step's 15 tests together peak at
# 8.1 GiB at the most (the sum of each test's largest peak; the largest
# file 1.6 GiB), so 10G (all of them at once beside the node's 2G reserve,
# as --node-reserve) takes a node beside a few UI tests, where the 13G of
# every heavy step took only an idle one. This machine's reserve (a tenth
# of its memory) is not the node's.
# mitcad#4759: still no node in bundle-dev-862, whose nodes had 8.4 GiB
# available beside the check's tests. All at once is not the step's need:
# its runner fits its tests into the memory it has, and its longest tests
# set its time. So the floor is its tests' need on one host, by the nodes'
# profiles each time (corpus_node_least: mitcad-testrun --memory-need, what
# ends them as early as all at once, with the runner's own; 3.6 GiB by
# those profiles of 2.12.2026, against 10 GiB all at once), beside the
# node's reserve; 10G only when the runner cannot tell (an older one), and
# MITCAD_CORPUS_NODE_LEAST fixes it. Through the cluster's test queue the
# step asks the queue for a node (its claim held on one until that has the
# room, mitcad-testrun --queue), and it waits for one up to
# CORPUS_NODE_WAIT seconds before it runs here, the reason in its line.
CORPUS_NODE_LEAST_GIVEN=${MITCAD_CORPUS_NODE_LEAST:-}
CORPUS_NODE_LEAST=${MITCAD_CORPUS_NODE_LEAST:-10G}
CORPUS_NODE_RESERVE=${MITCAD_CORPUS_NODE_RESERVE:-2G}
CORPUS_NODE_WAIT=${MITCAD_CORPUS_NODE_WAIT:-300}
# mitcad#4802: the whole step on one node ran its tests one node's room at
# a time (900 to 1700 s in December 2026). With the cluster's test queue
# and a runner that has --node-only, the step's runner runs here and places
# each corpus test through the queue as a node-only entry, so that the
# tests spread over the nodes: each waits for a node (one is held for it as
# for a long entry) up to CORPUS_NODE_WAIT seconds from the step's start,
# after which this machine may take those no node took; each test's
# children fit the smallest node, and keep the node's reserve there.
# MITCAD_CORPUS_SPREAD=0 keeps the whole step on one node (mitcad#4759).
CORPUS_SPREAD=${MITCAD_CORPUS_SPREAD:-1}
# The time scale of a slower machine (MITCAD_TEST_TIME_SCALE, mitcad#2683,
# tools/test-time-scale.sh): the UI tests' and the layout probe's limits
# here; the ctests' timeouts when configuring, the corpus children's and the
# tests' own speed checks when they run, from the same variable.
# shellcheck source=tools/test-time-scale.sh
source "$PIPE/tools/test-time-scale.sh"
test_time_scale_read || exit 2
# What runs beside what (mitcad#2886): the decisions, with their self-test
# (the ctest repo.check-step-order) and the steps' order in its head.
# shellcheck source=tools/check-step-order.sh
source "$PIPE/tools/check-step-order.sh"
# The memory of the crates' test build beside the build step, in its own
# scope (mitcad#3010): its self-test is the ctest repo.scope-memory.
# shellcheck source=tools/scope-memory.sh
source "$PIPE/tools/scope-memory.sh"
# The f3d designs parts' header lines in the corpus step's output: its
# self-test is the ctest repo.corpus-part-headers.
source "$PIPE/tools/corpus-part-headers.sh"
UI_TIMEOUT_WRITTEN=$UI_TIMEOUT
UI_TIMEOUT=$((UI_TIMEOUT * TIME_SCALE))
LAYOUT_TIMEOUT=$((120 * TIME_SCALE))

UI_JOBS=${MITCAD_UI_JOBS:-4}
UI_JOBS_GIVEN=0
# The UI tests run again after failing among the others, at once
# (mitcad#2177).
UI_RETRY_JOBS=${MITCAD_UI_RETRY_JOBS:-3}
UI=auto
CTEST=auto
CTEST_JOBS=$(($(nproc) / 4))
[ "$CTEST_JOBS" -ge 1 ] || CTEST_JOBS=1
# The test runner (tools/testrun, mitcad#790), built with the project; its
# most tests at once only when --ctest-jobs is given.
TESTRUN=${MITCAD_TESTRUN:-auto}
TESTRUN_BIN=$BUILD/core/mitcad-testrun
# A pinned pipeline's own runner (G6, 2.12.2026): check-slot.sh builds it in
# the pinned checkout and names it here.
if [ -n "${MITCAD_TESTRUN_BIN:-}" ] && [ -x "$MITCAD_TESTRUN_BIN" ]; then
  TESTRUN_BIN=$MITCAD_TESTRUN_BIN
fi
TESTRUN_JOBS=""
CORPUS=auto
CORPUS_TESTS_AT_ONCE=""
CORPUS_JOBS=""
MEMORY=${MITCAD_CHECK_MEMORY:-auto}
OVERLAP=${MITCAD_CHECK_OVERLAP:-auto}
# The cluster's test queue (mitcad#2906): QUEUE_MODE as asked, QUEUE=1 once
# it answers after the build (queue_up).
QUEUE_MODE=${MITCAD_CHECK_QUEUE:-auto}
QUEUE=0
# The heavy steps on the cluster's nodes (mitcad#2995): NODE_STEPS_MODE as
# asked, NODE_STEPS=1 once the switch is on and the runner can
# (node_steps_check).
NODE_STEPS_MODE=${MITCAD_CHECK_NODE_STEPS:-auto}
NODE_STEPS=0
# How long a heavy step waits for the node the cluster's test queue holds
# for it before it runs here (mitcad_private#396, node_try); a step's own
# NODE_WAIT (the corpus step's) wins.
STEP_NODE_WAIT=${MITCAD_STEP_NODE_WAIT:-60}
# The crates' test build's: longer than any build step, at whose end the
# check stops the request (cargo_ask_node).
CARGO_NODE_WAIT=${MITCAD_CARGO_NODE_WAIT:-7200}
FULL=0
DRY=0
FRESH=()
# --ports-cached and --configured (configure_run, configure_done).
PORTS_CACHED=0
CONFIGURED=0
ONLY=""
# A release gate's passes of the geometry ctests (mitcad#1822).
RELEASE_PASSED=""
RELEASE_TAG=""
ALL_GEOMETRY=0
# The ctests labelled extra-slow (mitcad#5264): leave (the default), add or
# only (--extra-slow, --only-extra-slow).
EXTRA_SLOW=leave
EXTRA_SLOW_LABEL=extra-slow
# The test categories that run (mitcad#4909, --categories): empty is every one.
CATEGORIES=""
# The dropped tests' list (MITCAD_TEST_DROP_FILE, --no-test-drop; the test drop
# functions below).
TEST_DROP_FILE=${MITCAD_TEST_DROP_FILE:-}
TEST_DROP_OFF=0
ARGS=("$@")
while [ $# -gt 0 ]; do
  case $1 in
    --ui-jobs) UI_JOBS=$2; UI_JOBS_GIVEN=1; shift 2 ;;
    --ui-retry-jobs) UI_RETRY_JOBS=$2; shift 2 ;;
    --ui) UI=$2; shift 2 ;;
    --full | --release) FULL=1; shift ;;
    --ctest) CTEST=$2; shift 2 ;;
    --ctest-jobs) CTEST_JOBS=$2; TESTRUN_JOBS=$2; shift 2 ;;
    --testrun) TESTRUN=$2; shift 2 ;;
    --corpus) CORPUS=$2; shift 2 ;;
    --corpus-tests) CORPUS_TESTS_AT_ONCE=$2; shift 2 ;;
    --corpus-jobs) CORPUS_JOBS=$2; shift 2 ;;
    --memory) MEMORY=$2; shift 2 ;;
    --overlap) OVERLAP=$2; shift 2 ;;
    --queue) QUEUE_MODE=$2; shift 2 ;;
    --node-steps) NODE_STEPS_MODE=$2; shift 2 ;;
    --fresh) FRESH=(--fresh); shift ;;
    --ports-cached) PORTS_CACHED=1; shift ;;
    --configured) CONFIGURED=1; shift ;;
    --only) ONLY=$2; shift 2 ;;
    --dry-run) DRY=1; shift ;;
    --release-passed) RELEASE_PASSED=$2; shift 2 ;;
    --release-tag) RELEASE_TAG=$2; shift 2 ;;
    --all-geometry) ALL_GEOMETRY=1; shift ;;
    --extra-slow) EXTRA_SLOW=add; shift ;;
    --only-extra-slow) EXTRA_SLOW=only; shift ;;
    --categories) CATEGORIES=$2; shift 2 ;;
    --no-test-drop) TEST_DROP_FILE=""; TEST_DROP_OFF=1; shift ;;
    -h | --help) sed -n '3,/^set -uo/{/^set -uo/d;s/^# \{0,1\}//;p}' "$SELF"; exit 0 ;;
    *) echo "unknown option $1 (--help)" >&2; exit 2 ;;
  esac
done
case $CORPUS in auto | always | never) ;; *) echo "--corpus auto, always or never" >&2; exit 2 ;; esac
case $UI in auto | all) ;; *) echo "--ui auto or all" >&2; exit 2 ;; esac
case $CTEST in auto | all) ;; *) echo "--ctest auto or all" >&2; exit 2 ;; esac
case $TESTRUN in auto | off) ;; *) echo "--testrun auto or off" >&2; exit 2 ;; esac
case $OVERLAP in auto | off) ;; *) echo "--overlap auto or off" >&2; exit 2 ;; esac
case $QUEUE_MODE in auto | off) ;; *) echo "--queue auto or off" >&2; exit 2 ;; esac
case $NODE_STEPS_MODE in auto | off) ;; *) echo "--node-steps auto or off" >&2; exit 2 ;; esac
[[ $UI_RETRY_JOBS =~ ^[1-9][0-9]*$ ]] || { echo "--ui-retry-jobs a number of at least 1" >&2; exit 2; }
if [ -n "$CATEGORIES" ]; then
  [[ ,$CATEGORIES, =~ ^,((bundle|twice-daily),)+$ ]] ||
    { echo "--categories a comma-separated list of bundle, twice-daily" >&2; exit 2; }
  [ "$FULL" = 0 ] || { echo "--categories is not for --full: the full and release checks run every category" >&2; exit 2; }
fi
if [ "$FULL" = 1 ]; then
  CTEST=all
  CORPUS=always
  UI=all
fi
# Only the extra-slow ctests (mitcad#5264): without --only, the steps that
# build them and the ctest step.
if [ "$EXTRA_SLOW" = only ] && [ -z "$ONLY" ]; then
  ONLY=configure,build,ctest
fi
# The test runner's arguments of a release gate's ctest step.
RELEASE_ARGS=()
if [ -n "$RELEASE_PASSED$RELEASE_TAG" ] || [ "$ALL_GEOMETRY" = 1 ]; then
  [ "$FULL" = 1 ] || { echo "--release-passed, --release-tag and --all-geometry are for --full" >&2; exit 2; }
  [ -n "$RELEASE_PASSED" ] && [ -n "$RELEASE_TAG" ] ||
    { echo "--release-passed DIR and --release-tag X.Y.Z-rcN go together" >&2; exit 2; }
  RELEASE_ARGS=(--release-passed "$RELEASE_PASSED" --release-tag "$RELEASE_TAG")
  [ "$ALL_GEOMETRY" = 0 ] || RELEASE_ARGS+=(--all-geometry)
fi
# A dry run keeps no history, holds no memory scope and takes no slot
# (it still says which memory mode a run would take).
MEMORY_ASKED=$MEMORY
if [ "$DRY" = 1 ]; then
  TIMINGS=$LOGS/dry-run.tsv
  HISTORY=/dev/null
  MEMORY=none
fi

# mib size: a size such as 12G, 1536M or 800K (MemoryMax's, bytes without
# a unit) in MiB.
mib() {
  local n=${1%[KkMmGgTt]}
  case $1 in
    *[Kk]) echo $((n / 1024)) ;;
    *[Mm]) echo "$n" ;;
    *[Gg]) echo $((n * 1024)) ;;
    *[Tt]) echo $((n * 1024 * 1024)) ;;
    *) echo $((n / 1024 / 1024)) ;;
  esac
}

# caller_slice: the slice of the user's systemd this script runs in (the
# last *.slice below user@<uid>.service in its cgroup, e.g. a job slice
# with a memory ceiling of its own), empty outside the user's systemd.
caller_slice() {
  local path part slice="" parts=()
  path=$(sed -n 's/^0:://p' /proc/self/cgroup 2> /dev/null)
  [[ $path == */user@*.service/* ]] || return 0
  IFS=/ read -ra parts <<< "${path#*/user@*.service/}"
  for part in "${parts[@]}"; do
    [[ $part == *.slice ]] && slice=$part
  done
  echo "$slice"
}

# limit_above_mib: the smallest memory.max of the cgroups this script runs
# in (its own and every one above it), in MiB; nothing when none is set.
limit_above_mib() {
  local path dir value least=""
  path=$(sed -n 's/^0:://p' /proc/self/cgroup 2> /dev/null)
  [ -n "$path" ] || return 0
  dir=/sys/fs/cgroup$path
  while [ "$dir" != /sys/fs/cgroup ] && [ -n "$dir" ]; do
    value=$(cat "$dir/memory.max" 2> /dev/null)
    if [[ $value =~ ^[0-9]+$ ]]; then
      value=$((value / 1024 / 1024))
      if [ -z "$least" ] || [ "$value" -lt "$least" ]; then least=$value; fi
    fi
    dir=${dir%/*}
  done
  echo "$least"
}

# check_slice name bytes: a transient slice of the user's systemd with the
# memory limit (and no swap), through systemd's D-Bus API.
check_slice() {
  busctl --user call org.freedesktop.systemd1 /org/freedesktop/systemd1 org.freedesktop.systemd1.Manager \
    StartTransientUnit 'ssa(sv)a(sa(sv))' "$1" fail 3 MemoryMax t "$2" MemorySwapMax t 0 \
    Description s "tools/check-all.sh in $ROOT" 0 > /dev/null 2>&1
}

# virtual_machine: why this machine is a virtual one, nothing on bare
# metal: systemd-detect-virt --vm, WSL (a container to systemd, a Hyper-V
# guest underneath), or the hypervisor flag in /proc/cpuinfo (seen in a
# chroot or build root too, where systemd-detect-virt may not answer).
virtual_machine() {
  local kind
  kind=$(systemd-detect-virt --vm 2> /dev/null) && [ -n "$kind" ] && [ "$kind" != none ] &&
    { echo "a virtual machine ($kind, systemd-detect-virt)"; return; }
  grep -qiE 'microsoft|wsl' /proc/sys/kernel/osrelease 2> /dev/null &&
    { echo "WSL (/proc/sys/kernel/osrelease)"; return; }
  grep -qw hypervisor /proc/cpuinfo 2> /dev/null &&
    { echo "a virtual machine (the hypervisor flag in /proc/cpuinfo)"; return; }
  return 0
}

# meminfo_mib key: a /proc/meminfo value in MiB (0 when unknown).
meminfo_mib() {
  local kib
  kib=$(sed -n "s/^$1: *\([0-9]*\) kB/\1/p" /proc/meminfo 2> /dev/null)
  echo $((${kib:-0} / 1024))
}

# The memory mode (mitcad#872): a fixed limit (--memory SIZE,
# MITCAD_CHECK_MEMORY, or "auto" in a virtual machine: 12G), or on bare
# metal with "auto" the budget from the free memory (DYNAMIC): the slice's
# limit is the machine's memory less the reserve, and the test runner and
# the corpus tests' children start only while the memory available
# exceeds the reserve by what they are predicted to take. MEMORY_MODE is
# the line the run's first lines print.
DYNAMIC=""
RESERVE_MIB=""
MEMORY_MODE=""
if [ "$MEMORY_ASKED" = auto ] || [ "$MEMORY_ASKED" = dynamic ]; then
  vm=""
  [ "$MEMORY_ASKED" = dynamic ] || vm=$(virtual_machine)
  if [ -n "$vm" ]; then
    [ "$DRY" = 1 ] || MEMORY=12G
    MEMORY_MODE="memory: a fixed 12G, the machine is $vm (the budget from the free memory is for bare metal; --memory or MITCAD_CHECK_MEMORY sets the size)"
  else
    total=$(meminfo_mib MemTotal)
    RESERVE_MIB=$((total / 10))
    [ "$RESERVE_MIB" -ge 4096 ] || RESERVE_MIB=4096
    [ -z "${MITCAD_CHECK_RESERVE:-}" ] || RESERVE_MIB=$(mib "$MITCAD_CHECK_RESERVE")
    DYNAMIC=1
    hard=$((total - RESERVE_MIB))
    # No larger than the nearest limit above (2.12.2026, check pipeline
    # plan G1: the slice's 55.9G never bound under the jobs slice's 36G, so
    # memory pressure built up until oomd killed the whole check instead).
    above=$(limit_above_mib)
    if [ -n "$above" ] && [ "$above" -lt "$hard" ]; then
      hard=$above
    fi
    [ "$hard" -ge 4096 ] || hard=4096
    [ "$DRY" = 1 ] || MEMORY=${hard}M
    how="bare metal"
    [ "$MEMORY_ASKED" = auto ] || how="dynamic: --memory or MITCAD_CHECK_MEMORY"
    MEMORY_MODE="memory: the budget from the free memory ($how): tests and corpus children start while the memory available exceeds a reserve of ${RESERVE_MIB}M by what they take, read again before each start (available now $(meminfo_mib MemAvailable)M of ${total}M); the slice's limit ${hard}M"
  fi
elif [ "$MEMORY_ASKED" = none ]; then
  MEMORY_MODE="memory: no limit (--memory none)"
else
  MEMORY_MODE="memory: a fixed $MEMORY_ASKED (--memory or MITCAD_CHECK_MEMORY)"
fi
# The test runner's and the corpus children's side of the budget.
RUNNER_MEMORY=()
if [ -n "$DYNAMIC" ]; then
  RUNNER_MEMORY=(--memory-budget free --memory-reserve "${RESERVE_MIB}M")
  export MITCAD_CORPUS_RESERVE=${RESERVE_MIB}M
fi

# The whole run under the memory limit (the script again, inside it), when
# the user's systemd can do it: in a slice of its own with the limit,
# beneath the slice the caller runs in (so that a job slice's ceiling holds
# it too), where the test runner (mitcad-testrun) starts each test's scope
# beside the check, so that the limit covers the tests as well. The slice
# goes when the run ends (or this script is stopped). Without busctl, in a
# scope with the limit in the caller's slice.
if [ "$MEMORY" != none ] && [ -z "${MITCAD_CHECK_SCOPE:-}" ]; then
  if command -v systemd-run > /dev/null && systemd-run --user --scope --quiet true 2> /dev/null; then
    parent=$(caller_slice)
    slice=${parent:-app.slice}
    slice=${slice%.slice}-check$$.slice
    if command -v busctl > /dev/null && check_slice "$slice" $(($(mib "$MEMORY") * 1024 * 1024)); then
      trap 'systemctl --user stop "$slice" 2> /dev/null' EXIT
      trap 'exit 129' HUP
      trap 'exit 130' INT
      trap 'exit 143' TERM
      # In the background, so that a signal reaches the traps at once.
      MITCAD_CHECK_SCOPE=$MEMORY MITCAD_CHECK_SLICE=$slice systemd-run --user --scope --quiet \
        --slice="$slice" -- "$SELF" "${ARGS[@]}" &
      wait $!
      exit
    fi
    MITCAD_CHECK_SCOPE=$MEMORY exec systemd-run --user --scope --quiet ${parent:+--slice="$parent"} \
      -p MemoryMax="$MEMORY" -p MemorySwapMax=0 -- "$SELF" "${ARGS[@]}"
  fi
  echo "note: no systemd scope for the memory limit; running without it"
fi
if [ -n "${MITCAD_CHECK_SLICE:-}" ]; then
  echo "== memory limit $MITCAD_CHECK_SCOPE (systemd slice $MITCAD_CHECK_SLICE, the tests' scopes in it too)"
elif [ -n "${MITCAD_CHECK_SCOPE:-}" ]; then
  echo "== memory limit $MITCAD_CHECK_SCOPE (systemd scope)"
fi
echo "== $MEMORY_MODE"
test_time_scale_head "$UI_TIMEOUT_WRITTEN" "$CORPUS_TIMEOUT"
export CMAKE_BUILD_PARALLEL_LEVEL=${CMAKE_BUILD_PARALLEL_LEVEL:-$(($(nproc) / 2))}
# Cargo's jobs unless set (mitcad#2844): half the cores, at most 8 and at
# most one per 3 GiB of the memory available now (MemAvailable, or the
# check's limit when that is smaller; MITCAD_CARGO_JOB_MIB, in MiB, changes
# the 3 GiB), at least one. A rustc job of the test build takes up to about
# 2.5 GiB (a large crate, or a test binary's link): 12 jobs peaked at 21.6G
# and were killed for memory beside the machine's other work (0.78.0's
# release candidates), and at 16 jobs a fresh build peaked at 12.7G, past
# the check's limit then (17.10.2026); at 8 it peaked at 10.7G.
# cargo_jobs_default [RESERVE_MIB [PER_JOB_MIB]]: with a reserve (the
# crates' test build beside the build step, mitcad#2886), that much of the
# memory available is left to the rest of the machine first; with a
# PER_JOB_MIB, one job per that much (cargo_early's, mitcad#3025).
cargo_jobs_default() {
  local mib per=${2:-${MITCAD_CARGO_JOB_MIB:-3072}} limit reserve=${1:-0}
  [[ $per =~ ^[1-9][0-9]*$ ]] || per=3072
  mib=$(meminfo_mib MemAvailable)
  if [ "$MEMORY" != none ]; then
    limit=$(mib "$MEMORY")
    [ "$limit" -ge "$mib" ] || mib=$limit
  fi
  if [ "$reserve" -gt 0 ] && [ "$mib" -gt 0 ]; then
    mib=$((mib - reserve))
    [ "$mib" -ge 1 ] || mib=1
  fi
  step_order_cargo_jobs "$mib" "$(nproc)" "$per"
}
# The compile gate (2.12.2026, check pipeline plan G1): every rustc of
# every cargo here takes its memory from one machine-wide budget, so cargo
# runs as many jobs as the cores allow and the gate decides how many
# compile at once (by memory counted ahead, not by MemAvailable at the
# start, which two checks or a lab beside saw as the same free memory).
# Rust alone may have a gate of its own (MITCAD_RUSTC_GATE, W-312): then
# RUSTC_WRAPPER names that one, while the budget and the C++ launchers stay
# MITCAD_COMPILE_GATE's, so that no C++ command of a warm build folder
# changes. Neither gate goes behind the other as MITCAD_GATE_CHAIN: a unit
# would take its memory twice. Tested by repo.check-step-order.
compile_gate() {
  local rust=${MITCAD_COMPILE_GATE:-} given=${MITCAD_RUSTC_GATE:-} other=""
  # a_gate PATH: whether it is one of the two gates, by another path too.
  a_gate() {
    [ "$1" = "$MITCAD_COMPILE_GATE" ] && return 0
    [ -n "$given" ] || return 1
    [ "$1" = "$given" ] || [ "$1" -ef "$given" ] || [ "$1" -ef "$MITCAD_COMPILE_GATE" ]
  }
  GATE_BUDGET_MIB=""
  if [ -n "${MITCAD_COMPILE_GATE:-}" ] && [ -x "$MITCAD_COMPILE_GATE" ] && [ "$DRY" = 0 ]; then
    GATE_BUDGET_MIB=$("$MITCAD_COMPILE_GATE" --budget 2> /dev/null) || GATE_BUDGET_MIB=""
    [[ $GATE_BUDGET_MIB =~ ^[0-9]+$ ]] || GATE_BUDGET_MIB=""
  fi
  if [ -n "$GATE_BUDGET_MIB" ]; then
    if [ -n "$given" ]; then
      if [ -f "$given" ] && [ -x "$given" ]; then
        rust=$given
        [ "$given" = "$MITCAD_COMPILE_GATE" ] || other=$given
      else
        echo "== pipeline: gate: MITCAD_RUSTC_GATE $given is not an executable file; rustc goes through $MITCAD_COMPILE_GATE"
      fi
      # One that the caller's own check left there.
      if [ -n "${MITCAD_GATE_CHAIN:-}" ] && a_gate "$MITCAD_GATE_CHAIN"; then
        unset MITCAD_GATE_CHAIN
      fi
    fi
    if [ -n "${RUSTC_WRAPPER:-}" ] && ! a_gate "$RUSTC_WRAPPER"; then
      export MITCAD_GATE_CHAIN=$RUSTC_WRAPPER
    fi
    export RUSTC_WRAPPER=$rust
    if [ -z "${CARGO_BUILD_JOBS:-}" ]; then
      CARGO_BUILD_JOBS=$(($(nproc) / 2))
      [ "$CARGO_BUILD_JOBS" -ge 1 ] || CARGO_BUILD_JOBS=1
    fi
    echo "== pipeline: gate: every compile takes memory from $MITCAD_COMPILE_GATE (budget ${GATE_BUDGET_MIB}M;" \
      "rustc through RUSTC_WRAPPER${other:+, its own gate $other}${MITCAD_GATE_CHAIN:+ before $MITCAD_GATE_CHAIN}, C++ compiles and links through" \
      "the configure's launchers); cargo jobs $CARGO_BUILD_JOBS"
  elif [ -n "${MITCAD_COMPILE_GATE:-}" ] && [ "$DRY" = 0 ]; then
    echo "== pipeline: gate: $MITCAD_COMPILE_GATE does not answer; cargo's jobs by the memory available as before"
  fi
}
compile_gate
if [ -z "${CARGO_BUILD_JOBS:-}" ]; then
  CARGO_BUILD_JOBS=$(cargo_jobs_default)
  echo "== cargo jobs $CARGO_BUILD_JOBS (by the cores and the memory available)"
fi
export CARGO_BUILD_JOBS

# The UI tests show no windows here, whatever the caller's environment says.
unset MITCAD_UI_VISIBLE

wanted() {
  if [ "$DRY" = 1 ]; then
    case $1 in configure | build | fmt | clippy | deps | guide | root-compile) return 1 ;; esac
  fi
  [ -z "$ONLY" ] || [[ ",$ONLY," == *",$1,"* ]]
}
# ctest_named: the ctests named in --only (ctest:<name>), one a line, and the
# dropped tests' leads this tree forces (drop_ctest_forced).
ctest_named() {
  { tr ',' '\n' <<< "$ONLY" | sed -n 's/^ctest://p'; drop_ctest_forced; } | awk '!seen[$0]++'
}
ui_wanted() {
  [ -z "$ONLY" ] || [[ ",$ONLY," == *",ui,"* ]] || [[ ",$ONLY," == *",ui-$1,"* ]] || drop_ui_forced "$1"
}
# ui_named name: the UI test is named in --only, or a forced lead of the
# dropped tests, so it runs whatever changed.
ui_named() { [[ ",$ONLY," == *",ui-$1,"* ]] || drop_ui_forced "$1"; }

now_us() { echo "${EPOCHREALTIME/[.,]/}"; }
# seconds_since start_us: the seconds since then, to a tenth.
seconds_since() {
  local tenths=$((($(now_us) - $1) / 100000))
  # The clock can step back (time synchronisation).
  [ "$tenths" -ge 0 ] || tenths=0
  echo "$((tenths / 10)).$((tenths % 10))"
}

STARTED=$(date '+%Y-%m-%d %H:%M')
RUN_START=$(now_us)
FAILED=0
# Whether this run built: only then are the passes of the corpus and of the
# UI tests kept for their sources.
BUILT=0
mkdir -p "$LOGS"
# The crashes of this run (tools/testrun/README.md, "The memory of a crash's
# backtrace"): the folder where the hosts of its tests mark which crash has a
# full backtrace, and keep the copy of a crashed large program that gdb reads
# in little memory. A folder of the run's own: a late test of an ended run
# finds none, and never marks a crash of this one. It goes with the run; what
# a killed run left goes here.
CRASH_GDB=$LOGS/crash-gdb/run-$RUN_START
crash_gdb_end() { rm -rf "$LOGS/crash-gdb"; }
if [ "$DRY" = 0 ]; then
  crash_gdb_end
  if mkdir -p "$CRASH_GDB"; then
    export MITCAD_CRASH_GDB_DIR=$CRASH_GDB
    trap crash_gdb_end EXIT
  fi
fi
# Each step's time in the last run that ran it (not skipped), which orders
# the UI tests.
declare -A LAST
if [ -f "$HISTORY" ]; then
  while IFS=$'\t' read -r _ name seconds result; do
    [ "$result" = skipped ] || LAST[$name]=${seconds%.*}
  done < "$HISTORY"
fi
printf 'step\tseconds\tresult\n' > "$TIMINGS"

# The test categories (--categories, mitcad#4909): the categories file of
# $MITCAD_TEST_CATEGORIES_REF (origin/dev unless set), never the checked
# tree's, into check-logs/test-categories.tsv; what the tree changes against
# that ref (check-logs/category-changes.diff, git diff -U0, and the changed
# paths, category-changed.txt), for the tests whose own files changed; and
# UI_CATEGORY, each listed UI test's category, with the lines for a beginning
# of names, which a UI test not listed follows (without one it is in
# "bundle"). MITCAD_TEST_CATEGORIES_FILE names the file instead of the ref (a
# tree without git, as a release root's mirror; mitcad#4909). A tree that
# changes the file itself does not leave out the tests of its changed lines
# (category_changed_lines), so that no branch moves its own test out of its
# own check; when that cannot be told from the lines, every category
# (CATEGORIES emptied). Without a file, every test
# is in "bundle": a run without "bundle" in --categories is refused (exit 2),
# since it would run nothing and pass.
CATEGORY_FILE=""
CATEGORY_CHANGES=""
CATEGORY_CHANGED=""
# BEGIN category functions (tools/test_ctest_fingerprints.py sources this block)
UI_CATEGORY_NAMES=()
UI_CATEGORY_VALUES=()
UI_CATEGORY_STARTS=()
UI_CATEGORY_START_VALUES=()
# category_ui_load file: the name and category of each listed UI test, and of
# each "<beginning>*" line that can fit one ("*" fits every test).
category_ui_load() {
  local name word
  UI_CATEGORY_NAMES=()
  UI_CATEGORY_VALUES=()
  UI_CATEGORY_STARTS=()
  UI_CATEGORY_START_VALUES=()
  while IFS=$'\t' read -r name word _; do
    case $name in "*" | "u*" | "ui*" | ui-*) ;; *) continue ;; esac
    case $word in
      bundle | twice-daily)
        if [[ $name == *"*" ]]; then
          UI_CATEGORY_STARTS+=("${name%"*"}")
          UI_CATEGORY_START_VALUES+=("$word")
        else
          UI_CATEGORY_NAMES+=("${name#ui-}")
          UI_CATEGORY_VALUES+=("$word")
        fi
        ;;
    esac
  done < "$1"
}
# ui_category_out name: the UI test's category (its last line, else that of the
# longest beginning that fits its ui-<name>, else "bundle") is not among
# CATEGORIES (comma-separated; empty: every category runs).
ui_category_out() {
  [ -n "$CATEGORIES" ] || return 1
  local index start category="" longest=-1
  for ((index=${#UI_CATEGORY_NAMES[@]}-1; index>=0; index--)); do
    if [[ "${UI_CATEGORY_NAMES[index]}" == "$1" ]]; then
      category=${UI_CATEGORY_VALUES[index]}
      break
    fi
  done
  if [ -z "$category" ]; then
    category=bundle
    for ((index=${#UI_CATEGORY_STARTS[@]}-1; index>=0; index--)); do
      start=${UI_CATEGORY_STARTS[index]}
      if [[ "ui-$1" == "$start"* ]] && [ ${#start} -gt "$longest" ]; then
        category=${UI_CATEGORY_START_VALUES[index]}
        longest=${#start}
      fi
    done
  fi
  [[ ",$CATEGORIES," != *",$category,"* ]]
}
# category_changed_lines file diff: the tests (or families, "<stem>.*") of the
# lines a tree adds to or removes from tools/test-categories.tsv, once each,
# sorted, from its git diff -U0 of that file alone; file: the categories file
# the check reads. A changed comment or empty line adds none. Fails, and every
# category runs, when the lines do not tell which tests they move: a numbered
# group's declaration (family, distinct), a "<beginning>*" line other than
# "<stem>.*" (the default "*" too), a line that does not parse, a part of a
# family (it follows its family alone), or a diff without a line.
category_changed_lines() {
  awk -F'\t' '
    function trim(text) { gsub(/^[ \t\r]+|[ \t\r]+$/, "", text); return text }
    FILENAME == ARGV[1] {
      name = trim($1)
      if (trim($2) == "family" && name ~ /\.\*$/) family[substr(name, 1, length(name) - 2)] = 1
      next
    }
    /^@@ / { inside = 1; next }
    /^diff / { inside = 0; next }
    !inside || !/^[-+]/ { next }
    {
      changed = 1
      $0 = substr($0, 2)
      if ($0 ~ /^[ \t\r]*(#|$)/) next
      name = trim($1)
      word = trim($2)
      stem = name
      if (name !~ /^[^ \t*]+(\.\*)?$/ || (word != "bundle" && word != "twice-daily")) { bad = 1; exit }
      if (sub(/\.[0-9]+$/, "", stem) && (stem in family)) { bad = 1; exit }
      if (!(name in seen)) { seen[name] = 1; print name }
    }
    END { exit bad || !changed }' "$1" "$2" | LC_ALL=C sort
  return "${PIPESTATUS[0]}"
}
# category_add_lines file word name...: gives the tests the category in the
# file: both readers (category_ui_load, tools/ctest-fingerprints.py) let a
# name's last line win. The file may end without a line break.
category_add_lines() {
  local file=$1 word=$2 name
  shift 2
  [ -z "$(tail -c 1 "$file")" ] || echo >> "$file"
  for name in "$@"; do
    printf '%s\t%s\t%s\tchanged line of the checked tree\n' "$name" "$word" "$(date +%F)" >> "$file"
  done
}
# UI_SHARED_CHANGED: the changed files of tools/ui-scripts that no UI test has
# the name of (edit-in-place-part.json, which several tests run), a line each.
UI_SHARED_CHANGED=""
# category_shared_scripts file: sets it from the changed paths in file.
category_shared_scripts() {
  local path name
  UI_SHARED_CHANGED=""
  while IFS= read -r path; do
    case $path in tools/ui-scripts/*) ;; *) continue ;; esac
    name=${path#tools/ui-scripts/}
    [ ! -e "tools/ui-${name%%.*}-test.sh" ] || continue
    UI_SHARED_CHANGED="$UI_SHARED_CHANGED${UI_SHARED_CHANGED:+$'\n'}ui-scripts/$name"
  done < "$1"
}
# ui_own_changed name: the checked tree changes the UI test's own files (its
# script, tools/ui-scripts/<name>.*) against the categories' ref, or a script
# without a test of its own name that this test's script names: no other test
# would tell that such a change broke it. For a Docked run's twin
# (ui_docked_base) its script's files too.
ui_own_changed() {
  [ -s "$CATEGORY_CHANGED" ] || return 1
  local name base=""
  ! declare -F ui_docked_base > /dev/null || base=$(ui_docked_base "$1")
  for name in "$1" ${base:+"$base"}; do
    ! grep -qE "^tools/(ui-$name-test\.sh|ui-scripts/$name\.)" "$CATEGORY_CHANGED" || return 0
    [ -z "$UI_SHARED_CHANGED" ] || [ ! -e "tools/ui-$name-test.sh" ] ||
      ! grep -qF -e "$UI_SHARED_CHANGED" "tools/ui-$name-test.sh" || return 0
  done
  return 1
}
# END category functions
categories_setup() {
  local ref=${MITCAD_TEST_CATEGORIES_REF:-origin/dev} from at name names=() lines=$LOGS/category-lines
  CATEGORY_FILE=$LOGS/test-categories.tsv
  CATEGORY_CHANGES=$LOGS/category-changes.diff
  CATEGORY_CHANGED=$LOGS/category-changed.txt
  : > "$CATEGORY_CHANGES"
  : > "$CATEGORY_CHANGED"
  at=$(git rev-parse -q --verify "$ref^{commit}" 2> /dev/null) || at=""
  if [ -n "${MITCAD_TEST_CATEGORIES_FILE:-}" ] && [ -s "$MITCAD_TEST_CATEGORIES_FILE" ]; then
    cp "$MITCAD_TEST_CATEGORIES_FILE" "$CATEGORY_FILE"
    from="$MITCAD_TEST_CATEGORIES_FILE"
  elif [ -n "$at" ] && git show "$at:tools/test-categories.tsv" > "$CATEGORY_FILE" 2> /dev/null; then
    from="$ref at ${at:0:9}"
  else
    : > "$CATEGORY_FILE"
    from=""
  fi
  if [ -n "$at" ]; then
    git diff -U0 --no-color --no-ext-diff "$at...HEAD" > "$CATEGORY_CHANGES" 2> /dev/null || : > "$CATEGORY_CHANGES"
    git diff --name-only --no-color "$at...HEAD" > "$CATEGORY_CHANGED" 2> /dev/null || : > "$CATEGORY_CHANGED"
  fi
  category_shared_scripts "$CATEGORY_CHANGED"
  if [ -z "$from" ]; then
    # No file (a clone without the ref, a dev before the file): every test is
    # in bundle. Only a run of bundle may go on; any other would run nothing.
    if [[ ",$CATEGORIES," != *",bundle,"* ]]; then
      echo "== categories: no tools/test-categories.tsv ($ref or MITCAD_TEST_CATEGORIES_FILE): --categories $CATEGORIES would run nothing" >&2
      exit 2
    fi
    from="none: $ref has no tools/test-categories.tsv"
  fi
  if grep -qxF tools/test-categories.tsv "$CATEGORY_CHANGED"; then
    if git cat-file -e HEAD:tools/test-categories.tsv 2> /dev/null &&
      git diff -U0 --no-color --no-ext-diff "$at...HEAD" -- tools/test-categories.tsv > "$lines.diff" 2> /dev/null &&
      category_changed_lines "$CATEGORY_FILE" "$lines.diff" > "$lines.txt"; then
      # No mapfile: the self-test runs this function in macOS's bash 3.2 too.
      while IFS= read -r name; do names+=("$name"); done < "$lines.txt"
      # In the category this run has: "bundle", or a run without it (twice-daily
      # alone) its first.
      if [[ ",$CATEGORIES," == *",bundle,"* ]]; then
        category_add_lines "$CATEGORY_FILE" bundle ${names[@]+"${names[@]}"}
      else
        category_add_lines "$CATEGORY_FILE" "${CATEGORIES%%,*}" ${names[@]+"${names[@]}"}
      fi
    else
      echo "== categories: every category runs: the checked tree changes tools/test-categories.tsv against $ref in" \
        "lines that name no single tests (a numbered group's declaration, a beginning of names or the default," \
        "or a line that does not parse)"
      CATEGORIES=""
      return 0
    fi
  fi
  category_ui_load "$CATEGORY_FILE"
  echo "== categories: $CATEGORIES (tools/test-categories.tsv of $from); a test of another category runs" \
    "only when named in --only or when this tree changes its own files or its line in tools/test-categories.tsv"
  # Never as "every category runs": that line says that no category was left
  # out. Nor as "run": one that passed with these sources is still skipped.
  if [ ${#names[@]} -gt 0 ]; then
    echo "== categories: ${#names[@]} tests of changed lines are not left out: ${names[*]}"
  fi
}
[ -z "$CATEGORIES" ] || categories_setup

# record step seconds result: a row of the table; "ok", "ok-again" (a UI
# test that passed when run again alone, mitcad#657), "written" (a list a
# test wrote, to be committed with the change: the command walk's lookups,
# mitcad#3036) and "skipped" pass.
record() {
  printf '%s\t%s\t%s\n' "$1" "$2" "$3" >> "$TIMINGS"
  printf '%s\t%s\t%s\t%s\n' "$STARTED" "$1" "$2" "$3" >> "$HISTORY"
  case $3 in ok | ok-again | written | skipped | -) ;; *) FAILED=1 ;; esac
}

# step name command...: runs a step, its output in check-logs/<name>.log.
# The commands do not inherit the test lock (descriptor 9): a process left
# behind would hold it after the check.
step() {
  local name=$1 start result
  shift
  start=$(now_us)
  echo "== $name"
  if "$@" > "$LOGS/$name.log" 2>&1 9>&-; then
    result=ok
  else
    result=FAIL
    tail -n 40 "$LOGS/$name.log"
  fi
  record "$name" "$(seconds_since "$start")" "$result"
  [ "$result" = ok ]
}

# --- The heavy steps on the cluster's nodes (mitcad#2995, --node-steps,
# tools/testrun/README.md "A check's heavy steps on nodes"): the build step,
# clippy, the crates' test build beside the build step and the corpus run,
# each on a free node of its own through mitcad-testrun --step-on-node, in
# this folder with this environment; here when no node takes it.
# cluster_switched_on: the cluster's folder is named and its switch is on.
cluster_switched_on() {
  [ -n "${MITCAD_CLUSTER:-}" ] && [ -f "$MITCAD_CLUSTER/enabled" ]
}
# caller_frees_lock: the caller holds a build lock that it frees at
# compile-done (it named the phase file; with the cluster off it holds the
# lock for the whole check, and a release or a run by hand names none).
caller_frees_lock() {
  [ -n "${MITCAD_PIPELINE_PHASE:-}" ] && cluster_switched_on
}
# node_steps_check: NODE_STEPS=1 when the steps may go to the nodes now:
# --node-steps auto, no dry run, the switch on and a test runner that has
# --step-on-node (an older build's has not). Called before the build step
# and again before the lint steps (the build made the runner); the
# background groups take the value they start with. NODE_PROFILES: the
# nodes' profiles for the corpus run's runner (the nodes do not share this
# machine's home folder), started from this machine's. NODE_WAITS: the
# runner has --node-wait and --memory-need (mitcad#4759; an older one has
# not, and would refuse them). HERE_PROFILES and PROFILES_ALSO: this
# machine's profiles, and whether the runner has --profiles-also to read
# them beside the nodes' (mitcad#4759, corpus_profiles_also).
NODE_PROFILES=""
NODE_WAITS=0
HERE_PROFILES=""
PROFILES_ALSO=0
# NODE_SPREAD: the runner has --node-only (mitcad#4802): the corpus step's
# tests spread over the nodes through the queue (CORPUS_SPREAD).
NODE_SPREAD=0
node_steps_check() {
  local was=$NODE_STEPS usage here_profiles
  NODE_STEPS=0
  NODE_WAITS=0
  PROFILES_ALSO=0
  NODE_SPREAD=0
  [ "$NODE_STEPS_MODE" = auto ] && [ "$DRY" = 0 ] && cluster_switched_on && [ -x "$TESTRUN_BIN" ] || return 0
  usage=$("$TESTRUN_BIN" --help 2> /dev/null)
  [[ $usage == *--step-on-node* ]] || return 0
  NODE_STEPS=1
  [[ $usage == *--node-wait* ]] && [[ $usage == *--memory-need* ]] && NODE_WAITS=1
  [[ $usage == *--profiles-also* ]] && PROFILES_ALSO=1
  [[ $usage == *--node-only* ]] && NODE_SPREAD=1
  NODE_PROFILES=${MITCAD_NODE_TEST_PROFILES:-$MITCAD_CLUSTER/state/node-test-profiles.json}
  here_profiles=${MITCAD_TEST_PROFILES:-$HOME/.mitcad/test-profiles.json}
  HERE_PROFILES=$here_profiles
  if [ ! -f "$NODE_PROFILES" ] && [ -f "$here_profiles" ]; then
    mkdir -p "$(dirname "$NODE_PROFILES")" && cp "$here_profiles" "$NODE_PROFILES"
  fi
  [ "$was" = 1 ] ||
    echo "== heavy steps on the cluster's nodes (mitcad#2995): the build, clippy, the crates' test build" \
      "and the corpus, each on a free node when one takes it, else here"
}
# node_try name log command...: the command on a free node (mitcad-testrun
# --step-on-node, its lines in check-logs/<name>.node-step.log and the run's
# output), its output into the log; not on a node that the UI tests have
# beside the ctest step (UI_BESIDE_NODES, mitcad#2886). Returns the
# command's status, or 75 when it did not run on a node (NODE_STEPS 0, no
# free node, the node lost or the step killed there for memory): the caller
# runs it here then.
node_try() {
  local name=$1 log=$2 status node args=()
  shift 2
  [ "$NODE_STEPS" = 1 ] || return 75
  for node in ${UI_BESIDE_NODES[@]+"${UI_BESIDE_NODES[@]}"}; do args+=(--no-node "$node"); done
  # A step's own need of a node's memory (NODE_LEAST, the corpus step's,
  # mitcad#4615); the runner's default (13G) otherwise.
  [ -z "${NODE_LEAST:-}" ] || args+=(--node-least "$NODE_LEAST")
  # How long it waits for a node (NODE_WAIT, the corpus step's,
  # mitcad#4759), through the cluster's test queue when the check's tests
  # go through it: the queue holds a node for the step until one has the
  # room. Every node step books through the queue then (mitcad_private#396:
  # a build step the agents placed beside the queue's tests ran node-147 out
  # of memory), waiting up to STEP_NODE_WAIT seconds unless it gives its
  # own NODE_WAIT; NODE_QUEUE=0 keeps a step out of it
  # (step_order_node_queue). A runner without --node-wait gets neither.
  if [ "$NODE_WAITS" = 1 ]; then
    local queue_args
    read -r -a queue_args <<< "$(step_order_node_queue "$QUEUE" "${NODE_QUEUE:-1}" "${NODE_WAIT:-}" "$STEP_NODE_WAIT")"
    args+=(${queue_args[@]+"${queue_args[@]}"})
  fi
  "$TESTRUN_BIN" --step-on-node ${args[@]+"${args[@]}"} --log "$log" -- "$@" \
    2> "$LOGS/$name.node-step.log" 9>&-
  status=$?
  sed "s/^mitcad-testrun --step-on-node: /   $name: /" "$LOGS/$name.node-step.log"
  return "$status"
}
# node_step name command...: as step, on a cluster node when one takes it
# (node_try), else here. NODE_STEP_RAN: where the last one ran, node or here.
NODE_STEP_RAN=""
node_step() {
  local name=$1 start result status
  shift
  start=$(now_us)
  echo "== $name"
  NODE_STEP_RAN=node
  node_try "$name" "$LOGS/$name.log" "$@"
  status=$?
  if [ "$status" = 75 ]; then
    NODE_STEP_RAN=here
    "$@" > "$LOGS/$name.log" 2>&1 9>&-
    status=$?
  fi
  if [ "$status" = 0 ]; then
    result=ok
  else
    result=FAIL
    tail -n 40 "$LOGS/$name.log"
  fi
  record "$name" "$(seconds_since "$start")" "$result"
  [ "$result" = ok ]
}
# corpus_spreads: whether the corpus step's tests spread over the nodes
# through the cluster's test queue (mitcad#4802): CORPUS_SPREAD not 0, a
# runner with --node-only (NODE_SPREAD) and the check's tests through the
# queue (QUEUE); else the whole step runs on one node (node_try).
corpus_spreads() {
  [ "$CORPUS_SPREAD" != 0 ] && [ "$NODE_SPREAD" = 1 ] && [ "$QUEUE" != 0 ]
}
# corpus_node_least ctest-arguments...: the memory a node must have
# available for the corpus run (mitcad#4759): MITCAD_CORPUS_NODE_LEAST when
# given; else its tests' need on one host by the nodes' profiles
# (mitcad-testrun --memory-need with the step's selection: what ends them
# as early as all of them at once, with the runner's own; bytes on its last
# line), in MiB rounded up, beside the node's reserve
# (CORPUS_NODE_RESERVE); else, from a runner without it, 10G
# (CORPUS_NODE_LEAST).
corpus_node_least() {
  local said need
  if [ -n "$CORPUS_NODE_LEAST_GIVEN" ] || [ "$NODE_WAITS" != 1 ]; then
    echo "$CORPUS_NODE_LEAST"
    return
  fi
  said=$("$TESTRUN_BIN" --build "$BUILD" --schedule --memory-need --no-cluster --no-queue \
    --profiles "$NODE_PROFILES" "$@" 2> /dev/null 9>&-)
  need=$(tail -n 1 <<< "$said")
  # Its line with the step's (standard error: the step's output).
  grep '^Memory need: ' <<< "$said" | sed 's/^/   corpus: /' >&2
  if [[ $need =~ ^[0-9]+$ ]] && [ "$need" -gt 0 ]; then
    echo "$(((need + 1048575) / 1048576 + $(mib "$CORPUS_NODE_RESERVE")))M"
  else
    echo "$CORPUS_NODE_LEAST"
  fi
}
# corpus_profiles_also folder: this machine's profiles as the corpus run on a
# node reads them beside the nodes' (mitcad#4759, mitcad-testrun
# --profiles-also: the newer runs and files of the two count), copied into
# the step's folder, which the node shares (it does not share this
# machine's home folder); the copy's path, or nothing from a runner without
# --profiles-also or without such profiles. The nodes' profiles learn only
# while the corpus runs on a node: in bundle-dev-866, its first run there in
# twelve days, their largest design peak was 1.6 GiB against 3.6 GiB here,
# and that design's children got a 4 GiB data limit instead of 7.3 GiB.
corpus_profiles_also() {
  local copy=$1/profiles-here.json
  [ "$PROFILES_ALSO" = 1 ] && [ -f "$HERE_PROFILES" ] || return 0
  [ "$HERE_PROFILES" -ef "$NODE_PROFILES" ] && return 0
  cp "$HERE_PROFILES" "$copy" 2> /dev/null && echo "$copy"
}

# ctest_rows log [seconds]: the tests of a ctest log that took 10 s (or
# the seconds given) or more, as rows "ctest:<name>" (not counted in the
# result: the step's row is).
ctest_rows() {
  local least=${2:-10}
  sed -nE 's/^ *[0-9]+\/[0-9]+ +Test +#[0-9]+: +([^ ]+) [ .]*(\**[A-Za-z ]+[a-z]) +([0-9.]+) sec$/\1\t\3\t\2/p' "$1" |
    while IFS=$'\t' read -r name seconds result; do
      if [ "${seconds%.*}" -ge "$least" ]; then
        case $result in Passed) result=ok ;; *Skipped*) result=skipped ;; *) result=${result//\*/} ;; esac
        printf '  ctest:%s\t%s\t%s\n' "$name" "$seconds" "$result" >> "$TIMINGS"
        # In the history too, so that a test's time can be compared between
        # runs; the step's own row says whether it failed.
        printf '%s\tctest:%s\t%s\t%s\n' "$STARTED" "$name" "$seconds" "$result" >> "$HISTORY"
      fi
    done
}

# A test slot, held on descriptor 9 from the first test step to the end:
# the first of the slot files that is free, tried again every 2 s.
LOCKED=0
take_lock() {
  [ "$LOCKED" = 1 ] && return
  local start slot file waiting=0
  start=$(now_us)
  while [ "$LOCKED" = 0 ]; do
    for slot in $(seq 1 "$SLOTS"); do
      file=$LOCK
      [ "$slot" = 1 ] || file=$LOCK.$slot
      exec 9>> "$file"
      if flock -n 9; then
        LOCKED=1
        echo "== test slot $slot ($file)"
        break
      fi
      exec 9>&-
    done
    if [ "$LOCKED" = 0 ]; then
      [ "$waiting" = 1 ] || echo "== waiting for a test slot ($LOCK and $((SLOTS - 1)) more)"
      waiting=1
      sleep 2
    fi
  done
  record "wait for a test slot" "$(seconds_since "$start")" -
}

# corpus_plan: CORPUS_TESTS_AT_ONCE and CORPUS_JOBS unless given. All the
# children together within the run's memory (its scope's limit, else what
# the machine has available) less 1G for ctest, the tests themselves and
# the binaries, and within the cores of a test slot.
corpus_plan() {
  local budget children cores
  if [ -n "$DYNAMIC" ]; then
    # The budget from the free memory: what is available now less the
    # reserve (the children wait for memory as they start, too).
    budget=$(($(meminfo_mib MemAvailable) - RESERVE_MIB))
  elif [ -n "${MITCAD_CHECK_SCOPE:-}" ]; then
    budget=$(mib "$MITCAD_CHECK_SCOPE")
  else
    budget=$(($(sed -n 's/^MemAvailable: *\([0-9]*\) kB/\1/p' /proc/meminfo) / 1024))
  fi
  children=$(((budget - 1024) / $(mib "$CORPUS_MEMORY")))
  cores=$(($(nproc) / SLOTS))
  [ "$children" -le "$cores" ] || children=$cores
  [ "$children" -ge 1 ] || children=1
  if [ -z "$CORPUS_TESTS_AT_ONCE" ]; then
    CORPUS_TESTS_AT_ONCE=1
    while [ $(((CORPUS_TESTS_AT_ONCE + 1) * (CORPUS_TESTS_AT_ONCE + 1))) -le "$children" ]; do
      CORPUS_TESTS_AT_ONCE=$((CORPUS_TESTS_AT_ONCE + 1))
    done
  fi
  if [ -z "$CORPUS_JOBS" ]; then
    CORPUS_JOBS=$((children / CORPUS_TESTS_AT_ONCE))
    [ "$CORPUS_JOBS" -ge 1 ] || CORPUS_JOBS=1
  fi
}

# files_digest path...: an md5sum line for each file under the paths, by
# path: tools/check-step-order.sh's step_order_files_digest, which its
# self-test checks. Python's caches and Markdown documents are left out:
# neither the corpus nor a UI test reads them, so editing a README or
# an API reference topic file reruns neither. (The MCP server embeds the
# topic files: the ctests' fingerprints count the files a crate includes,
# core.mcp's those.)
# A patch counts by the part patch applies, not its description
# (mitcad#4804).
files_digest() { step_order_files_digest "$@"; }

# corpus_dependencies: the resolved dependencies of the import's crates,
# with their versions and features (cargo tree; the checkout's paths left
# out, so that checkouts share the fingerprints), or, when cargo cannot
# tell them offline, Cargo.toml's and Cargo.lock's digests.
corpus_dependencies() {
  local crate selected=()
  for crate in "${CORPUS_CRATES[@]}"; do selected+=(-p "$crate"); done
  cargo tree --offline --locked --manifest-path core/Cargo.toml -e normal,build --prefix none -f '{p} {f}' \
    "${selected[@]}" 2> /dev/null | sed -E 's# \(/[^)]*\)##; s# \(\*\)$##' | sort -u ||
    md5sum core/Cargo.toml core/Cargo.lock
}

# corpus_folders: the folders of designs the corpus tests read, each once,
# a line each: "all <folder>" counts every file under it, "fcstd <folder>"
# the FreeCAD documents under it. Every folder a test of CORPUS_TESTS reads
# belongs here (mitcad#5134; path lists split at ":", the defaults the tests
# take included):
#   f3d.corpus_occt, _meshes, _import, _timeline: MITCAD_F3D_CORPUS (else
#     ~/f3d-corpus);
#   f3d.models_loft: MITCAD_F3D_MODELS (else ~/f3d-models);
#   f3d.corpus_designs.*: MITCAD_F3D_CORPUS, MITCAD_F3D_BACKUP and the
#     `*-reported` folders beside each of their folders (f3d_design_folders);
#   f3d.corpus_parameters: MITCAD_F3D_CORPUS, MITCAD_F3D_BACKUP and the
#     reference exports of MITCAD_F3D_DESIGN_REF;
#   freecad.corpus: MITCAD_FCSTD_CORPUS (the documents, their dumps and lab
#     queues);
#   freecad.corpus_designs: the FreeCAD documents under
#     the parent of each MITCAD_FCSTD_CORPUS folder (their `reported`
#     folders among them), only those: a parent may hold every other corpus;
#   ipt.corpus: MITCAD_IPT_CORPUS;
#   iam.corpus, iam.corpus_assembly.*, iam.corpus_reorient.*:
#     MITCAD_IAM_CORPUS, else MITCAD_IPT_CORPUS;
#   ifc.corpus: MITCAD_IFC_CORPUS;
#   solidcraft.corpus: MITCAD_SOLIDCRAFT_CORPUS.
# The folders by their real paths, so that one named twice, or through a
# link, counts once.
corpus_folders() {
  local dir beside f3d=() fcstd=() other=()
  IFS=: read -ra f3d <<< "${MITCAD_F3D_CORPUS:-$HOME/f3d-corpus}:${MITCAD_F3D_BACKUP:-}"
  IFS=: read -ra fcstd <<< "${MITCAD_FCSTD_CORPUS:-}"
  IFS=: read -ra other <<< "${MITCAD_F3D_MODELS:-$HOME/f3d-models}:${MITCAD_F3D_DESIGN_REF:-}:${MITCAD_IPT_CORPUS:-}:${MITCAD_IAM_CORPUS:-}:${MITCAD_IFC_CORPUS:-}:${MITCAD_SOLIDCRAFT_CORPUS:-}"
  {
    for dir in ${f3d[@]+"${f3d[@]}"} ${fcstd[@]+"${fcstd[@]}"} ${other[@]+"${other[@]}"}; do
      [ -n "$dir" ] && [ -d "$dir" ] && printf 'all %s\n' "$(realpath "$dir")"
    done
    for dir in ${f3d[@]+"${f3d[@]}"}; do
      [ -n "$dir" ] && [ -d "$dir" ] || continue
      for beside in "$(dirname "$dir")"/*-reported; do
        [ -d "$beside" ] && printf 'all %s\n' "$(realpath "$beside")"
      done
    done
    for dir in ${fcstd[@]+"${fcstd[@]}"}; do
      [ -n "$dir" ] && [ -d "$dir" ] && printf 'fcstd %s\n' "$(realpath "$dir/..")"
    done
  } | sort -u
  return 0
}

# corpus_files: the files of corpus_folders, with their sizes and times.
corpus_files() {
  local kind dir
  while read -r kind dir; do
    case $kind in
      all) find "$dir" -type f -printf '%p %s %T@\n' 2> /dev/null | sort ;;
      fcstd) find "$dir" -type f \( -name '*.FCStd' -o -name '*.fcstd' \) -printf '%p %s %T@\n' 2> /dev/null | sort ;;
    esac
  done < <(corpus_folders)
  return 0
}

corpus_fingerprint() {
  {
    files_digest "${CORPUS_SOURCES[@]}"
    corpus_dependencies
    corpus_files
  } | md5sum | cut -d' ' -f1
}

# ui_docked_base name: the test whose Docked passes the UI test runs as a test
# of its own (mitcad#5991): <base> of its "# check-all docked pass of: <base>"
# line (the twins tools/ui-docked-split.py writes, which source
# tools/ui-<base>-test.sh); nothing for any other test.
ui_docked_base() {
  sed -n '/^# check-all docked pass of: *\([A-Za-z0-9_-]*\).*/{s//\1/p;q;}' "tools/ui-$1-test.sh" 2> /dev/null
}

# ui_declared name: the areas tools/ui-<name>-test.sh declares it depends
# on ("# check-all sources: <path>..." lines). A declared part of the
# sketch (core/sketch...) counts the plain 2D geometry it builds on too
# (core/geom2d, moved out of the sketch by mitcad#4730).
ui_declared() {
  local declared base
  base=$(ui_docked_base "$1")
  if [ -n "$base" ]; then
    # A Docked run's twin: its script's areas, and the script itself.
    printf '%s tools/ui-%s-test.sh ' "$(ui_declared "$base")" "$base"
    return
  fi
  # (Read whole: $(...) would drop the last line's end, a blank here.)
  IFS= read -r -d '' declared < <(sed -n 's/^# check-all sources: *//p' "tools/ui-$1-test.sh") || :
  declared=${declared//$'\n'/ }
  case " $declared" in
    *" core/sketch"*) declared+="core/geom2d " ;;
  esac
  printf '%s' "$declared"
}

# ui_occt_modelling: the OCCT port's patches whose every changed file lies
# in OCCT's modelling toolkits, one path a line: src/ModelingData/ and
# src/ModelingAlgorithms/ but for the meshing (TKMesh) and the hidden lines
# (TKHLR), which the view and the drawings show (mitcad#2136). Such a patch
# changes what the geometry computes, as a change in geometry/ does, so it
# counts like geometry/ (for the smoke set and the tests that declare
# geometry) rather than as the base of every UI test. A patch with any
# other file (the OpenGL driver, TKernel's memory and signals, the data
# exchange) or with none found stays in the base, as do the port's other
# files and the rest of its portfile.
ui_occt_modelling() {
  local patches=("$UI_OCCT_PORT"/*.patch)
  [ -f "${patches[0]}" ] || return 0
  awk '
    function verdict() { if (file != "" && seen && !other) print file }
    FNR == 1 { verdict(); file = FILENAME; seen = 0; other = 0 }
    /^(\+\+\+ b|--- a)\// {
      path = substr($2, 3)
      seen = 1
      if (path !~ /^src\/(ModelingAlgorithms|ModelingData)\// || path ~ /^src\/ModelingAlgorithms\/(TKMesh|TKHLR)\//)
        other = 1
    }
    END { verdict() }' "${patches[@]}"
}

# ui_occt_portfile in|out: the port's portfile, only the lines that name
# a modelling patch (in) or all the others (out); UI_OCCT_MODELLING holds
# the patches.
ui_occt_portfile() {
  [ -f "$UI_OCCT_PORT/portfile.cmake" ] || return 0
  awk -v want="$1" '
    NR == FNR { sub(/.*\//, ""); if ($0 != "") modelling[$0] = 1; next }
    { line = $0; gsub(/^[ \t]+|[ \t]+$/, "", line) }
    (line in modelling) == (want == "in")' <(printf '%s\n' "$UI_OCCT_MODELLING") "$UI_OCCT_PORT/portfile.cmake"
}

# ui_occt_fingerprint: the digest of the modelling patches and of their
# lines in the portfile (their order).
ui_occt_fingerprint() {
  local patch
  {
    # Each by the part patch applies (mitcad#4804), as files_digest takes
    # them.
    while IFS= read -r patch; do
      [ -z "$patch" ] || printf '%s  %s\n' "$(step_order_patch_body "$patch" | md5sum | cut -d' ' -f1)" "$patch"
    done <<< "$UI_OCCT_MODELLING"
    ui_occt_portfile in
  } | md5sum | cut -d' ' -f1
}

# ui_base_files: from md5sum lines of UI_BASE's files, those of the base:
# not the other platforms' UI test registrations, the modelling patches or
# the portfile (whose other lines ui_base_fingerprint takes).
ui_base_files() {
  awk -v other="$UI_BASE_OTHER_PLATFORMS/" -v portfile="$UI_OCCT_PORT/portfile.cmake" '
    NR == FNR { if ($0 != "") modelling[$0] = 1; next }
    { path = substr($0, 35) }
    index(path, other) == 1 || path == portfile || (path in modelling) { next }
    { print }' <(printf '%s\n' "$UI_OCCT_MODELLING") -
}

# ui_base_fingerprint: the digest of the build files every UI test depends
# on (UI_BASE but for what ui_base_files leaves out, the portfile without
# the modelling patches' lines) and of the build's options (MITCAD_*
# switches, build type).
ui_base_fingerprint() {
  {
    files_digest "${UI_BASE[@]}" | ui_base_files
    ui_occt_portfile out | md5sum
    grep -sE '^(MITCAD_[A-Z0-9_]+:BOOL|CMAKE_BUILD_TYPE:STRING)=' "$BUILD/CMakeCache.txt" | sort
  } | md5sum | cut -d' ' -f1
}

# ui_cli_build: tools/cli/CMakeLists.txt without its test registrations
# (the if(BUILD_TESTING ...) blocks) and its comments: the lines that make
# mitcad-cli.
ui_cli_build() {
  awk '
    skip == 0 && /^if\(BUILD_TESTING/ { skip = 1; next }
    skip > 0 && /^[ \t]*if\(/ { skip++; next }
    skip > 0 && /^[ \t]*endif\(/ { skip--; next }
    skip == 0 && !/^[ \t]*(#|$)/' tools/cli/CMakeLists.txt
}

# ui_cli_fingerprint: the digest of mitcad-cli as the UI tests use it, which
# a declared tools/cli stands for (mitcad#2136): the program's own files
# (tools/cli/ but for the ctests' scripts, *.cmake and *.py, which its
# CMakeLists.txt runs with -P or Python and never builds; all of them when
# the build lines include a file), the build lines (ui_cli_build), and the
# fixtures of tools/cli/tests/ that UI material names: "cli/tests/<name>"
# in tools/ui-* (the tests, their helpers and tools/ui-scripts/), a
# $variable in the name standing for any text and every name taken as a
# prefix. The other fixtures are the ctests' (cli.*), which a new CLI test
# adds; a reference to the folder itself counts all of it.
ui_cli_fingerprint() {
  local files=() refs=() ref path
  mapfile -t files < <(find tools/cli -maxdepth 1 -type f -not -name '*.cmake' -not -name '*.py' | sort)
  if ui_cli_build | grep -q 'include('; then
    files+=(tools/cli/*.cmake)
  fi
  if grep -rqsE 'cli/tests/?([^/A-Za-z0-9_.${}-]|$)' tools/ui-*; then
    files+=(tools/cli/tests)
  else
    mapfile -t refs < <(grep -rhosE 'cli/tests/[A-Za-z0-9_.${}/-]+' tools/ui-* |
      sed -E 's#^cli/tests/##; s/\.+$//; s/\$\{?[A-Za-z0-9_]+\}?/*/g' | sort -u)
    for ref in ${refs[@]+"${refs[@]}"}; do
      for path in tools/cli/tests/$ref*; do
        [ -e "$path" ] && files+=("$path")
      done
    done
  fi
  {
    files_digest ${files[@]+"${files[@]}"}
    ui_cli_build
  } | md5sum | cut -d' ' -f1
}

# ui_layout_fingerprint: the digest of the main window's layout as the
# built application lays it out (tools/ui-layout.sh: the window's size and
# where its bars, docks and view are), which every UI test's clicks and
# screenshots depend on, whatever areas it declares (mitcad#412: a row
# added to the sketch palette made the window taller, and ui-report, which
# declares only app/report, was skipped). Fails when the application could
# not be asked; the line itself is kept as check-logs/ui-layout.txt.
ui_layout_fingerprint() {
  local layout
  layout=$(timeout -k 10 "$LAYOUT_TIMEOUT" bash tools/ui-layout.sh 2> "$LOGS/ui-layout.log" | grep '^Window layout: ') ||
    return 1
  echo "$layout" > "$LOGS/ui-layout.txt"
  md5sum <<< "$layout" | cut -d' ' -f1
}

# ui_smoke name: the UI test is in the smoke set.
ui_smoke() { [[ " ${UI_SMOKE[*]} " == *" $1 "* ]]; }

# ui_test_deps: what each UI test uses of the test library and of the UI test
# driver (mitcad#2173), once, from tools/ui-test-deps.py into
# UI_LIBRARY_DIGEST (the digest of the library's top-level code, the
# functions the test calls and the library files they name) and
# UI_DRIVER_FILES (the driver's core and the area files whose steps the
# test's scripts use); its table is kept as check-logs/ui-test-deps.tsv.
# When the helper fails, both stay empty and the whole library and driver
# count.
declare -A UI_LIBRARY_DIGEST UI_DRIVER_FILES
UI_TEST_DEPS_READ=0
ui_test_deps() {
  local name digest files
  if python3 tools/ui-test-deps.py plan --root . > "$LOGS/ui-test-deps.tsv" 2> "$LOGS/ui-test-deps.log"; then
    UI_TEST_DEPS_READ=1
    while IFS=$'\t' read -r name digest files; do
      UI_LIBRARY_DIGEST[$name]=$digest
      UI_DRIVER_FILES[$name]=$files
    done < "$LOGS/ui-test-deps.tsv"
  else
    echo "== tools/ui-test-deps.py failed (check-logs/ui-test-deps.log): the whole test library and UI test driver count"
  fi
}

# ui_fingerprint name base common layout: the digest of what the UI test
# depends on: the base's digest, the window's layout, the areas it
# declares (a declared tools/cli as UI_CLI_FINGERPRINT, a declared
# UI_DRIVER as the driver files it uses), its script and what it uses of
# the test library, for the smoke set the digest of what the application is
# built from (common), and for the smoke set and the tests that declare
# geometry the OCCT port's modelling patches (UI_OCCT_FINGERPRINT).
ui_fingerprint() {
  local source sources=() declared=() driver=() cli=0 geometry=0 digest
  read -ra declared <<< "$(ui_declared "$1")"
  for source in ${declared[@]+"${declared[@]}"}; do
    case $source in geometry | geometry/*) geometry=1 ;; esac
    if [ "$source" = tools/cli ]; then
      cli=1
    elif [ "$source" = "$UI_DRIVER" ]; then
      if [ -n "${UI_DRIVER_FILES[$1]:-}" ]; then
        read -ra driver <<< "${UI_DRIVER_FILES[$1]}"
      else
        driver=("${UI_DRIVER_ALL[@]}")
      fi
      sources+=("${driver[@]}")
    else
      sources+=("$source")
    fi
  done
  {
    echo "$2"
    echo "layout $4"
    if ui_smoke "$1"; then echo "smoke $3"; fi
    if ui_smoke "$1" || [ "$geometry" = 1 ]; then echo "occt $UI_OCCT_FINGERPRINT"; fi
    if [ "$cli" = 1 ]; then echo "cli $UI_CLI_FINGERPRINT"; fi
    if [ -n "${UI_LIBRARY_DIGEST[$1]:-}" ]; then
      echo "library ${UI_LIBRARY_DIGEST[$1]}"
      files_digest "tools/ui-$1-test.sh" ${sources[@]+"${sources[@]}"}
    else
      files_digest "tools/ui-$1-test.sh" "${UI_LIBRARY[@]}" ${sources[@]+"${sources[@]}"}
    fi
  } | md5sum | { read -r digest _ && echo "$digest"; }
}

# ui_fingerprints_all: every wanted UI test's fingerprint in one pass
# (tools/ui-fingerprints.py, the bytes of ui_fingerprint) into UI_ONE_PASS;
# ui_plan looks them up there and makes only what is missing with
# ui_fingerprint, a test at a time: that loop alone held the UI tests back
# 5 to 14 minutes after the build. Called once the digests it needs are
# known. The helper has 60 s (times the time scale); when it fails or is
# stopped nothing of it is used. A digest that misses a file would skip a
# test wrongly and nothing would say so: UI_FINGERPRINTS_COMPARED (20) of its
# tests, spread over them from another start in each check, are made both
# ways, and on any difference nothing of it is used. UI_ONE_PASS_SAID: what
# the plan's line says of it.
declare -A UI_ONE_PASS
UI_ONE_PASS_ASKED=0
UI_ONE_PASS_SAID=""
UI_FINGERPRINTS_COMPARED=20
ui_fingerprints_all() {
  local test name digest status start took compared from i names=() made=() differ=() deps=()
  local table=$LOGS/ui-fingerprints.tsv
  UI_ONE_PASS_ASKED=1
  UI_ONE_PASS=()
  for test in tools/ui-*-test.sh; do
    name=${test#tools/ui-}
    name=${name%-test.sh}
    case $name in macos*) continue ;; esac
    ui_wanted "$name" || continue
    names+=("$name")
    if ui_smoke "$name" && [ -z "$UI_COMMON_FINGERPRINT" ]; then
      UI_COMMON_FINGERPRINT=$(files_digest "${UI_COMMON[@]}" | md5sum | cut -d' ' -f1)
    fi
  done
  [ "$UI_TEST_DEPS_READ" = 0 ] || deps=(--deps "$LOGS/ui-test-deps.tsv")
  start=$(now_us)
  timeout -k 5 $((60 * TIME_SCALE)) python3 -I "$PIPE/tools/ui-fingerprints.py" --root . \
    --base "$UI_BASE_FINGERPRINT" --common "$UI_COMMON_FINGERPRINT" --layout "$UI_LAYOUT_FINGERPRINT" \
    --occt "$UI_OCCT_FINGERPRINT" --cli "$UI_CLI_FINGERPRINT" --smoke "${UI_SMOKE[@]}" \
    --library "${UI_LIBRARY[@]}" --driver "$UI_DRIVER" --driver-all "${UI_DRIVER_ALL[@]}" \
    ${deps[@]+"${deps[@]}"} --names ${names[@]+"${names[@]}"} > "$table" 2> "$LOGS/ui-fingerprints.log"
  status=$?
  took=$(seconds_since "$start")
  if [ "$status" != 0 ]; then
    UI_ONE_PASS_SAID="in $took s (it failed with status $status: check-logs/ui-fingerprints.log)"
    return 0
  fi
  while IFS=$'\t' read -r name digest; do
    [[ $digest =~ ^[0-9a-f]{32}$ ]] || continue
    UI_ONE_PASS[$name]=$digest
    made+=("$name")
  done < "$table"
  if [ ${#made[@]} -eq 0 ]; then
    UI_ONE_PASS_SAID="in $took s (it made none: check-logs/ui-fingerprints.log)"
    return 0
  fi
  start=$(now_us)
  compared=$UI_FINGERPRINTS_COMPARED
  [ "$compared" -le ${#made[@]} ] || compared=${#made[@]}
  from=$((RANDOM % ${#made[@]}))
  for ((i = 0; i < compared; i++)); do
    name=${made[$(((from + i * ${#made[@]} / compared) % ${#made[@]}))]}
    digest=$(ui_fingerprint "$name" "$UI_BASE_FINGERPRINT" "$UI_COMMON_FINGERPRINT" "$UI_LAYOUT_FINGERPRINT")
    [ "$digest" = "${UI_ONE_PASS[$name]}" ] || differ+=("ui-$name")
  done
  if [ ${#differ[@]} -gt 0 ]; then
    UI_ONE_PASS=()
    UI_ONE_PASS_SAID="in $took s (none used: another fingerprint than the loop's for ${differ[*]})"
    return 0
  fi
  UI_ONE_PASS_SAID="in $took s ($compared compared with the loop's in $(seconds_since "$start") s, the same)"
}

# ctest_plan: which ctests run (tools/ctest-fingerprints.py) into
# check-logs/ctest-plan.tsv, a line per test: name, run or skip,
# fingerprint, reason. Without a plan (the helper failed) every test runs.
# With a name (cargo-tests-plan: the crates' test build's look ahead,
# mitcad#2886), into check-logs/<name>.tsv and .log instead.
ctest_plan() {
  local name plan=${1:-ctest-plan} args=(--source "$ROOT" --build "$BUILD" --passed "$CTEST_PASSED" --mode "$CTEST"
    --exclude "$CORPUS_TESTS" --extra-slow "$EXTRA_SLOW")
  # The dropped tests as the list says now: a forced lead joins the names
  # (ctest_named, --force), a dropped test's row is rewritten below, as is
  # that of a test whose fixture's setup is dropped.
  drop_decide "${plan%-plan}"
  drop_needs "${plan%-plan}"
  while read -r name; do
    [ -n "$name" ] && args+=(--force "$name")
  done < <(ctest_named)
  wanted ctest || args+=(--forced-only)
  # The categories (mitcad#4909) only to a planner that has them: the
  # checked tree's own copy runs, and a tree from before them would stop on
  # the option; without it every category runs, as before (category_note).
  if [ -n "$CATEGORIES" ] && grep -q -- '--categories' tools/ctest-fingerprints.py; then
    args+=(--categories "$CATEGORIES" --categories-file "$CATEGORY_FILE" --changes "$CATEGORY_CHANGES")
  fi
  python3 tools/ctest-fingerprints.py plan "${args[@]}" > "$LOGS/$plan.tsv" 2> "$LOGS/$plan.log" || return
  drop_plan_rows "$LOGS/$plan.tsv"
}

# category_left_out plan.tsv: one line on the ctests the plan left out by
# their category (mitcad#4909) and those of another category it runs since
# their own files changed; or that the tree's planner cannot leave any out.
category_left_out() {
  [ -n "$CATEGORIES" ] || return 0
  if ! grep -q -- '--categories' tools/ctest-fingerprints.py; then
    echo "== ctest: categories: the tree's tools/ctest-fingerprints.py has no --categories: every category runs"
    return 0
  fi
  awk -F'\t' '$4 ~ /^category / { if ($2 == "skip") out++; else own++ }
    END { printf "== ctest: categories: %d tests of another category left out, %d run as their own files changed\n", out, own }' "$1"
}

# extra_slow_left_out plan.tsv: one line naming the ctests labelled
# extra-slow that the plan left out (mitcad#5264), each with what the plan
# would have done without the label ("changed": a scoped check would have
# run it); nothing when none was.
extra_slow_left_out() {
  awk -F'\t' '$2 == "skip" && $4 ~ /^extra-slow \(/ {
      why = $4; sub(/^extra-slow \(/, "", why); sub(/\)$/, "", why)
      names = names (names == "" ? "" : ", ") $1 " (" why ")"
    }
    END {
      if (names != "") print "== ctest: left out: extra-slow " names "; on request: --extra-slow or --only-extra-slow"
    }' "$1"
}

# BEGIN plan summary functions (tools/test_ctest_fingerprints.py sources this block)
# skipped_left_out plan.tsv: a line per reason of the ctests the plan skips
# ("passed with these sources", "full check only"), naming them in the
# plan's order, so that the log keeps why a test did not run: the slot's
# check-logs/ctest-plan.tsv is overwritten by its next check. The extra-slow
# and category skips have lines of their own (extra_slow_left_out,
# category_left_out), the dropped tests one here ("== ctest: dropped: ...").
skipped_left_out() {
  awk -F'\t' '$2 == "skip" && $4 ~ /^dropped / {
      dropped = dropped (dropped == "" ? "" : ", ") $1 " (" substr($4, 9) ")"
      next
    }
    $2 == "skip" && $4 != "" && $4 !~ /^extra-slow \(/ && $4 !~ /^category / {
      if (!($4 in names)) order[++n] = $4
      names[$4] = names[$4] " " $1
    }
    END {
      for (i = 1; i <= n; i++) print "== ctest: skipped, " order[i] ":" names[order[i]]
      if (dropped != "") print "== ctest: dropped: " dropped
    }' "$1"
}
# END plan summary functions

# BEGIN test drop functions (tools/test_ctest_fingerprints.py sources this block)
# The dropped tests (MITCAD_TEST_DROP_FILE, docs/development.md "Dropped
# tests"): the check pipeline's list, a line per test, tab-separated:
#   name ticket since devsha group lead|member proven reason
# (ticket: N or mitcad#N; since: epoch; devsha: origin/dev at the drop;
# proven: 0, or <epoch>:<log> once the lead passed in a check of its fix).
# Read again at each point that selects tests (drop_decide): the start, the
# ctest plan (and the crates' test build's), the corpus step and the UI plan.
DROP_NAMES=()
declare -A DROP_TICKET=() DROP_SINCE=() DROP_SHA=() DROP_GROUP=() DROP_ROLE=() DROP_PROVEN=() DROP_LEAD=()
declare -A DROP_DECISION=() DROP_FIX=() DROP_SEEN=() DROP_SUBJECTS_ALL=() DROP_SUBJECTS_OUT=()
# The tests not on the list that go with a dropped fixture setup (drop_needs),
# each with its setup's ticket.
declare -A DROP_ALSO=()
# The dropped ctests and corpus tests, one name a line, and the arguments that
# leave them out (none when nothing is dropped). A file, never one -E
# expression: ctest's regular expressions take about 1400 names (ctest_names),
# a file any number (--exclude-from-file, CMake 3.29).
DROP_FILE=""
DROP_OUT=()
DROP_FIXED=""
DROP_FORCED_CTEST=()
DROP_FORCED_UI=()
DROP_FORCED_CORPUS=()
DROP_NAME_RE='^[A-Za-z0-9_][A-Za-z0-9_.:+/-]*$'

# drop_read [file]: the list (TEST_DROP_FILE) into the DROP_* arrays; a line
# that does not parse is printed and ignored. Nothing without a file.
drop_read() {
  local file=${1:-$TEST_DROP_FILE} line n=0 name ticket since sha group role proven reason why
  DROP_NAMES=()
  DROP_TICKET=() DROP_SINCE=() DROP_SHA=() DROP_GROUP=() DROP_ROLE=() DROP_PROVEN=() DROP_LEAD=()
  [ -n "$file" ] && [ -f "$file" ] || return 0
  while IFS= read -r line || [ -n "$line" ]; do
    n=$((n + 1))
    [ -n "${line//[[:space:]]/}" ] || continue
    [[ $line == \#* ]] && continue
    IFS=$'\t' read -r name ticket since sha group role proven reason <<< "$line"
    ticket=${ticket#mitcad#}
    why=""
    if ! [[ $name =~ $DROP_NAME_RE ]]; then why="name"
    elif ! [[ $ticket =~ ^[0-9]+$ ]]; then why="ticket"
    elif ! [[ $since =~ ^[0-9]+$ ]]; then why="since"
    elif ! [[ $sha =~ ^[0-9a-f]{7,40}$ ]]; then why="dev's commit"
    elif ! [[ $group =~ $DROP_NAME_RE ]]; then why="group"
    elif [ "$role" != lead ] && [ "$role" != member ]; then why="lead or member"
    elif ! [[ $proven =~ ^(0|[0-9]+:.+)$ ]]; then why="proven"
    fi
    if [ -n "$why" ]; then
      echo "== test drop: line $n of $file ignored ($why): ${line:0:160}"
      continue
    fi
    [ -n "${DROP_TICKET[$name]+x}" ] || DROP_NAMES+=("$name")
    DROP_TICKET[$name]=$ticket
    DROP_SINCE[$name]=$since
    DROP_SHA[$name]=$sha
    DROP_GROUP[$name]=$group
    DROP_ROLE[$name]=$role
    DROP_PROVEN[$name]=$proven
    [ "$role" != lead ] || DROP_LEAD[$group]=$name
  done < "$file"
}

# drop_mainline: "^<ref>" of each published line this repository has
# (origin/dev, origin/features, origin/main), a word each.
drop_mainline() {
  local ref
  for ref in origin/dev origin/features origin/main; do
    git -C "$ROOT" rev-parse -q --verify "$ref^{commit}" > /dev/null 2>&1 && echo "^$ref"
  done
  return 0
}

# drop_fixed N devsha: whether this tree has the fix of mitcad#N, into
# DROP_FIXED: "carried" when a merge of fix-N, fix-N-*, intake-N-* or
# intake-red-N-* since dev's commit at the drop is on none of the published
# lines (a bundle carrying it, in any of its rounds), "published" when there
# is one only on them (the fix reached dev, features or main after the drop),
# else "none" (also when the commit is not in this repository: a line says
# so). An earlier round published before the drop is in that commit and does
# not count; "Merge ... 'origin/dev' into fix-N" does not match. The merges'
# subjects are read once per commit and point (drop_decide empties them).
drop_fixed() {
  local n=$1 sha=$2 re
  DROP_FIXED=none
  if ! git -C "$ROOT" cat-file -e "$sha^{commit}" 2> /dev/null; then
    echo "== test drop: mitcad#$n: dev's commit at the drop, $sha, is not in this repository: no fix"
    return 0
  fi
  if [ -z "${DROP_SUBJECTS_ALL[$sha]+x}" ]; then
    DROP_SUBJECTS_ALL[$sha]=$(git -C "$ROOT" log --merges --format=%s "$sha..HEAD" 2> /dev/null)
    # shellcheck disable=SC2046 # a word per published line
    DROP_SUBJECTS_OUT[$sha]=$(git -C "$ROOT" log --merges --format=%s HEAD $(drop_mainline) "^$sha" 2> /dev/null)
  fi
  re="^Merge (branch '|remote-tracking branch 'origin/)(fix-$n|fix-$n-[^']*|intake-$n-[^']*|intake-red-$n-[^']*)' into "
  if grep -qE "$re" <<< "${DROP_SUBJECTS_OUT[$sha]}"; then
    DROP_FIXED=carried
  elif grep -qE "$re" <<< "${DROP_SUBJECTS_ALL[$sha]}"; then
    DROP_FIXED=published
  fi
  return 0
}

# drop_kind name: ui (a UI test, ui-<name>), corpus (a test of the corpus
# group, CORPUS_TESTS) or ctest.
drop_kind() {
  if [[ $1 == ui-* ]]; then echo ui
  elif [[ $1 =~ $CORPUS_TESTS ]]; then echo corpus
  else echo ctest
  fi
}

# drop_escape name: the name as a regular expression of itself (the names
# hold no other special character, DROP_NAME_RE).
drop_escape() {
  local s=${1//./\\.}
  echo "${s//+/\\+}"
}

# drop_only_names name: --only names the test itself (ctest:<name>, ui-<name>,
# or corpus for a test of the corpus group).
drop_only_names() {
  case $(drop_kind "$1") in
    ui) [[ ",$ONLY," == *",$1,"* ]] ;;
    corpus) [[ ",$ONLY," == *",corpus,"* ]] ;;
    *) [[ ",$ONLY," == *",ctest:$1,"* ]] ;;
  esac
}

# drop_runs_tests: this run runs tests: no --only, or an --only that names
# more than configure and build (recheck.sh's build-only first run runs no
# forced lead).
drop_runs_tests() {
  local item
  [ -n "$ONLY" ] || return 0
  for item in ${ONLY//,/ }; do
    case $item in configure | build) ;; *) return 0 ;; esac
  done
  return 1
}

# drop_decide point: the list as it is now (read again), each test's decision
# into DROP_DECISION and check-logs/test-drop.tsv ("point name decision
# reason"): "drop" (it does not run), "force" (an unproven lead whose fix this
# tree carries; or whose fix is published and that --only names, the hand
# route to its proof) or "run" (by the usual rules: the lead is proven and the
# fix is in this tree). DROP_FILE (check-logs/test-drop-<point>.names, a file
# of each point's own, as the steps run beside each other) and DROP_OUT: the
# dropped tests ctest knows; DROP_FORCED_CTEST, DROP_FORCED_UI (names without
# ui-) and DROP_FORCED_CORPUS: the forced leads. A line per test whose decision
# is new in this shell; one line per point.
drop_decide() {
  local point=$1 name n fix decision why lead proven since dropped=0 forced=()
  DROP_FILE="" DROP_OUT=() DROP_ALSO=()
  DROP_DECISION=() DROP_FIX=() DROP_SUBJECTS_ALL=() DROP_SUBJECTS_OUT=()
  DROP_FORCED_CTEST=()
  DROP_FORCED_UI=()
  DROP_FORCED_CORPUS=()
  if [ "$point" = start ]; then
    DROP_SEEN=()
    : > "$LOGS/test-drop.tsv"
    if [ "$TEST_DROP_OFF" = 1 ]; then
      echo "== test drop: off (--no-test-drop): no test is dropped or forced"
      return 0
    fi
  fi
  [ -n "$TEST_DROP_FILE" ] || return 0
  drop_read
  if [ ${#DROP_NAMES[@]} -eq 0 ]; then
    [ "$point" != start ] || echo "== test drop: none ($TEST_DROP_FILE)"
    return 0
  fi
  DROP_FILE=$LOGS/test-drop-$point.names
  : > "$DROP_FILE"
  for name in "${DROP_NAMES[@]}"; do
    n=${DROP_TICKET[$name]}
    drop_fixed "$n" "${DROP_SHA[$name]}"
    fix=$DROP_FIXED
    lead=${DROP_LEAD[${DROP_GROUP[$name]}]:-}
    proven=0
    [ -z "$lead" ] || [ "${DROP_PROVEN[$lead]:-0}" = 0 ] || proven=1
    if [ "${DROP_ROLE[$name]}" = lead ] && [ "$proven" = 0 ]; then
      case $fix in
        carried) decision=force why="the lead, its fix carried" ;;
        published)
          if drop_only_names "$name"; then
            decision=force why="the lead, its fix published, named in --only"
          else
            decision=drop why="its fix published, the lead not proven"
          fi
          ;;
        *) decision=drop why="no fix in this tree" ;;
      esac
    elif [ "$proven" = 0 ]; then
      decision=drop why="its lead ${lead:-(none)} not proven"
    elif [ "$fix" = none ]; then
      decision=drop why="no fix in this tree"
    else
      decision=run why="the lead proven, the fix $fix"
    fi
    DROP_DECISION[$name]=$decision
    DROP_FIX[$name]=$fix
    case $decision in
      force)
        case $(drop_kind "$name") in
          ui) DROP_FORCED_UI+=("${name#ui-}") ;;
          corpus) DROP_FORCED_CORPUS+=("$name") ;;
          *) DROP_FORCED_CTEST+=("$name") ;;
        esac
        ;;
      drop)
        dropped=$((dropped + 1))
        if [[ $name != ui-* ]]; then
          echo "$name" >> "$DROP_FILE"
          DROP_OUT=(--exclude-from-file "$DROP_FILE")
        fi
        ;;
    esac
    printf '%s\t%s\t%s\tmitcad#%s, %s\n' "$point" "$name" "$decision" "$n" "$why" >> "$LOGS/test-drop.tsv"
    if [ "${DROP_SEEN[$name]:-}" != "$decision" ]; then
      DROP_SEEN[$name]=$decision
      since=$(date -d "@${DROP_SINCE[$name]}" '+%Y-%m-%d %H:%M' 2> /dev/null || echo "${DROP_SINCE[$name]}")
      echo "== test drop: $name $decision (mitcad#$n, ${DROP_ROLE[$name]}, group ${DROP_GROUP[$name]}," \
        "since $since; $point: $why)"
    fi
  done
  forced=(${DROP_FORCED_CTEST[@]+"${DROP_FORCED_CTEST[@]}"} ${DROP_FORCED_UI[@]+"${DROP_FORCED_UI[@]/#/ui-}"}
    ${DROP_FORCED_CORPUS[@]+"${DROP_FORCED_CORPUS[@]}"})
  echo "== test drop: at $point: $dropped dropped${forced[*]:+, forced: ${forced[*]}}"
}

# drop_listing: ctest's own listing of the build's tests, as JSON.
drop_listing() { ctest --test-dir "$BUILD" --show-only=json-v1 2> /dev/null; }

# drop_needs point: the tests that need a dropped fixture setup are dropped
# with it, on the list or not: ctest and the test runner add a required
# fixture's setup to any selection, so one test left that asks for it would
# bring the dropped setup back. On through the setups that need such a test,
# and with the fixture's cleanups. A member that returns while its setup is
# still dropped (dropped again as a group of its own) waits for it so. A
# forced lead runs all the same, and its setup with it: its proof needs both.
drop_needs() {
  local point=$1 name setup n group role since
  [ ${#DROP_OUT[@]} -gt 0 ] || return 0
  while IFS=$'\t' read -r name setup; do
    # A line without a setup: why the listing could not be read.
    if [ -z "$setup" ]; then
      echo "$name"
      continue
    fi
    n=${DROP_TICKET[$setup]} group=${DROP_GROUP[$setup]} role=member since=${DROP_SINCE[$setup]}
    if [ -n "${DROP_TICKET[$name]+x}" ]; then
      n=${DROP_TICKET[$name]} group=${DROP_GROUP[$name]} role=${DROP_ROLE[$name]} since=${DROP_SINCE[$name]}
      DROP_DECISION[$name]=drop
    else
      DROP_ALSO[$name]=$n
    fi
    echo "$name" >> "$DROP_FILE"
    printf '%s\t%s\tdrop\tmitcad#%s, needs %s, which is dropped\n' "$point" "$name" "$n" "$setup" >> "$LOGS/test-drop.tsv"
    since=$(date -d "@$since" '+%Y-%m-%d %H:%M' 2> /dev/null || echo "$since")
    echo "== test drop: $name drop (mitcad#$n, $role, group $group, since $since; $point: it needs $setup, which is dropped)"
  done < <(drop_listing | python3 -I -c '
import json, sys
try:
    tests = json.load(sys.stdin)["tests"]
    with open(sys.argv[1], encoding="utf-8") as f:
        gone = {name: name for name in f.read().split("\n") if name}
except (OSError, ValueError, KeyError) as e:
    sys.exit("== test drop: no listing of the tests, a dropped setup may run with a test that needs it: %s" % e)
forced = set(sys.argv[2:])
sets, uses = {}, {}  # test: the fixtures it sets up; the ones it requires or cleans up
for t in tests:
    p = {x.get("name"): x.get("value") for x in t.get("properties", [])}
    sets[t["name"]] = p.get("FIXTURES_SETUP") or []
    uses[t["name"]] = (p.get("FIXTURES_REQUIRED") or []) + (p.get("FIXTURES_CLEANUP") or [])
listing, more = set(gone), True
while more:
    more = False
    lost = {f: gone[name] for name in gone for f in sets.get(name, [])}
    for name, fixtures in uses.items():
        root = next((lost[f] for f in fixtures if f in lost), None)
        if root and name not in gone and name not in forced:
            gone[name] = root
            more = True
for name, root in gone.items():
    if name not in listing:
        print("%s\t%s" % (name, root))
' "$DROP_FILE" ${DROP_FORCED_CTEST[@]+"${DROP_FORCED_CTEST[@]}"} 2>&1)
}

# drop_ctest_forced: the forced ctest leads, a line each, when this run runs
# tests (drop_runs_tests).
drop_ctest_forced() {
  if drop_runs_tests; then
    printf '%s\n' ${DROP_FORCED_CTEST[@]+"${DROP_FORCED_CTEST[@]}"}
  fi | sed '/^$/d'
  return 0
}

# drop_ui_forced name: the UI test is a forced lead and this run runs tests.
drop_ui_forced() {
  drop_runs_tests || return 1
  [[ " ${DROP_FORCED_UI[*]} " == *" $1 "* ]]
}

# drop_ui_any: a UI test is a forced lead and this run runs tests.
drop_ui_any() { drop_runs_tests && [ ${#DROP_FORCED_UI[@]} -gt 0 ]; }

# drop_corpus_forced: a corpus test is a forced lead and this run runs tests.
drop_corpus_forced() { drop_runs_tests && [ ${#DROP_FORCED_CORPUS[@]} -gt 0 ]; }

# drop_corpus_leads: the forced corpus leads as one -R expression.
drop_corpus_leads() {
  local name out=""
  for name in ${DROP_FORCED_CORPUS[@]+"${DROP_FORCED_CORPUS[@]}"}; do
    out+="${out:+|}^$(drop_escape "$name")\$"
  done
  echo "$out"
}

# drop_corpus_dropped: a test of the corpus group is dropped.
drop_corpus_dropped() {
  local name
  for name in ${DROP_NAMES[@]+"${DROP_NAMES[@]}"}; do
    [ "${DROP_DECISION[$name]:-}" = drop ] && [ "$(drop_kind "$name")" = corpus ] && return 0
  done
  return 1
}

# drop_plan_rows plan.tsv: the plan's rows of the dropped tests become "skip",
# reason "dropped mitcad#N" (the fingerprint kept). The names go through a file
# (<names>.tickets): one argument holds only about 128 KB.
drop_plan_rows() {
  local name
  [ ${#DROP_OUT[@]} -gt 0 ] || return 0
  {
    for name in "${DROP_NAMES[@]}"; do
      [ "${DROP_DECISION[$name]:-}" != drop ] || printf '%s\t%s\n' "$name" "${DROP_TICKET[$name]}"
    done
    for name in "${!DROP_ALSO[@]}"; do
      printf '%s\t%s\n' "$name" "${DROP_ALSO[$name]}"
    done
  } > "$DROP_FILE.tickets"
  awk -F'\t' -v OFS='\t' '
    NR == FNR { ticket[$1] = $2; next }
    ($1 in ticket) { $2 = "skip"; $4 = "dropped mitcad#" ticket[$1] }
    { print }' "$DROP_FILE.tickets" "$1" > "$1.drop" && mv "$1.drop" "$1"
}

# drop_lead_result step log lead...: a line per forced lead of the step with
# its result, "== test drop: <lead> ran: ok|FAIL|not run (mitcad#N, carried
# or published, <branch> <commit>)", the proof the pipeline reads (only "ok"
# proves). A ctest's or a corpus test's from the step's own log (its result
# line "Test #n: <name> ... Passed", whatever its time), a UI test's from its
# row (TIMINGS; ok-again is "FAIL (passed only when run again)").
drop_lead_result() {
  local step=$1 log=$2 lead name line result where
  shift 2
  [ $# -gt 0 ] || return 0
  where="$(git -C "$ROOT" symbolic-ref -q --short HEAD 2> /dev/null || echo detached)"
  where+=" $(git -C "$ROOT" rev-parse --short=9 HEAD 2> /dev/null)"
  for lead in "$@"; do
    if [ "$step" = ui ]; then
      name=ui-$lead
      result=$(awk -F'\t' -v n="$name" '$1 == n { r = $3 } END { print r }' "$TIMINGS" 2> /dev/null)
      case $result in
        ok) ;;
        ok-again) result="FAIL (passed only when run again)" ;;
        "" | skipped) result="not run" ;;
        *) result=FAIL ;;
      esac
    else
      name=$lead
      line=$(grep -E "Test +#[0-9]+: +$(drop_escape "$name") " "$log" 2> /dev/null | tail -n 1)
      case $line in
        "") result="not run" ;;
        *" Passed "*) result=ok ;;
        *Skipped*) result="not run" ;;
        *) result=FAIL ;;
      esac
    fi
    printf '%s\t%s\tran\t%s\n' "$step" "$name" "$result" >> "$LOGS/test-drop.tsv"
    echo "== test drop: $name ran: $result (mitcad#${DROP_TICKET[$name]:-?}, ${DROP_FIX[$name]:-?}, $where)"
  done
}
# END test drop functions
# The list's first read: the decisions for the steps this run wants (ctest_named,
# ui_wanted, corpus_step), and check-logs/test-drop.tsv started.
drop_decide start
# The corpus step's selection and whether its pass is kept (corpus_step), and
# the UI step's forced leads (ui_plan).
CORPUS_SELECT=(-R "$CORPUS_TESTS")
CORPUS_KEEP=1
UI_DROP_LEADS=()

# ctest_names file: the tests of the plan that run, one name a line, into
# the file (for mitcad-testrun --tests-from and ctest --tests-from-file):
# one -R expression of every name grows past what ctest's regular
# expressions take (about 1400 names; mitcad#2579). Fails when the plan
# runs no test.
ctest_names() {
  awk -F'\t' '$2 == "run" { print $1 }' "$LOGS/ctest-plan.tsv" > "$1"
  [ -s "$1" ]
}

# testrun_lines results.tsv: mitcad-testrun's results as ctest prints them,
# so that what reads ctest's output reads the runner's too (ctest_rows, the
# passes that tools/ctest-fingerprints.py keeps, the release scripts): the
# output of each test that did not pass (marked "| ", from its log), a
# result line per test, ctest's summary and its list of failed tests.
testrun_lines() {
  local results=$1 logs=$2 name kind log
  awk -F'\t' 'NR > 1 && $2 != "passed" && $2 != "skipped" { print $1 }' "$results" | while read -r name; do
    log=$logs/$(tr -c 'A-Za-z0-9._\n-' '_' <<< "$name")
    # A test rerun after its memory limit ended in its rerun; a rerun log
    # older than the run's own is an earlier run's, left in the slot
    # (mitcad#6222).
    if [ -f "$log.rerun.log" ] && { [ ! -f "$log.log" ] || [ "$log.rerun.log" -nt "$log.log" ]; }; then
      log=$log.rerun.log
    else
      log=$log.log
    fi
    echo "---- $name: output ($log)"
    [ -f "$log" ] && sed 's/^/| /' "$log"
  done
  awk -F'\t' '
    function verdict(kind) {
      if (kind == "passed") return "   Passed"
      if (kind == "skipped") return "***Skipped"
      if (kind == "failed") return "***Failed"
      if (kind == "timeout") return "***Timeout"
      if (kind == "not run") return "***Not Run"
      if (kind == "killed for memory") return "***Killed for memory"
      return "***Environment"
    }
    function status(kind) {
      if (kind == "not run") return "Not Run"
      if (kind == "killed for memory") return "Killed for memory"
      return toupper(substr(kind, 1, 1)) substr(kind, 2)
    }
    NR == 1 { next }
    {
      n++; name[n] = $1; kind[n] = $2
      end = $3 + $4; if (end > total) total = end
      dots = 48 - length($1); if (dots < 3) dots = 3
      printf "%3d/%d Test #%d: %s %s %s %7.2f sec\n", n, rows, n, $1, substr("................................................", 1, dots), verdict($2), $4
      if ($2 != "passed" && $2 != "skipped") failed++
    }
    END {
      if (n == 0) exit
      printf "\n%d%% tests passed, %d tests failed out of %d\n\n", int(100 * (n - failed) / n), failed, n
      printf "Total Test time (real) = %.2f sec\n", total
      if (failed == 0) exit
      print "\nThe following tests FAILED:"
      for (i = 1; i <= n; i++) if (kind[i] != "passed" && kind[i] != "skipped") printf "\t%3d - %s (%s)\n", i, name[i], status(kind[i])
    }' rows="$(($(wc -l < "$results") - 1))" "$results"
}

# measured_lines logs started: the numbers the step's tests measured, passed or
# not (mitcad#6366): each line a test printed as "measured: <text>" (CMake's
# message(STATUS) puts "-- " before it), from its own log, which the slot's next
# check overwrites, as "   <test>: measured: <text>". Only logs newer than
# STARTED (the step's changed.txt, written before the runner starts) count.
# Tested by repo.check-measured-lines.
measured_lines() {
  local logs=$1 started=$2 log name text
  grep -rlE --include='*.log' '^[0-9]+: (-- )?measured: ' "$logs" 2> /dev/null | LC_ALL=C sort |
    while IFS= read -r log; do
      [ "$log" -nt "$started" ] || continue
      name=$(basename "$log" .log)
      sed -nE 's/^[0-9]+: (-- )?(measured: .*)$/\2/p' "$log" | while IFS= read -r text; do
        corpus_part_headers_clean "   $name: $text"
      done
    done
  return 0
}

# changed_files: the paths this checkout changes against the ref of the test
# categories (MITCAD_TEST_CATEGORIES_REF, default origin/dev: the branch the
# tree goes to), since their merge base, committed or not, one per line;
# against origin/main when that ref is missing (dev is thousands of files
# ahead of it, mitcad#6474), nothing when there is neither. Tested by
# repo.ctest-fingerprints.
changed_files() {
  local base
  base=$(git -C "$ROOT" merge-base "${MITCAD_TEST_CATEGORIES_REF:-origin/dev}" HEAD 2> /dev/null) ||
    base=$(git -C "$ROOT" merge-base origin/main HEAD 2> /dev/null) || return 0
  { git -C "$ROOT" diff --name-only "$base" HEAD; git -C "$ROOT" diff --name-only HEAD; } |
    sort -u
}

# test_step name fallback-jobs ctest-arguments...: the step's ctests
# (ctest's -R/-E selection, and with TESTRUN_NAMES only the tests that
# file names, one a line) through the test runner, mitcad-testrun
# --schedule (tools/testrun: each test in a systemd scope of its own, by
# a memory budget from the check's limit and a CPU gate, with the
# machine's profiles in ~/.mitcad/test-profiles.json), its output in
# check-logs/<name>.log and the runner's report, results and each test's log
# in build/dev/testrun/<name>/; without the runner (not built, --testrun
# off), or when it does not finish (it cannot list the tests, it stops),
# ctest -j <fallback-jobs> in a test slot as before. A runner that did not
# finish fails in a row of its own ("<name>: mitcad-testrun") beside the
# fallback's, so that a step never passes on a runner that failed; with
# TESTRUN_EXPECT (the step has tests to run, mitcad#2579) a run of no test
# fails too (the runner's results empty, ctest's --no-tests=error).
test_step() {
  local name=$1 jobs=$2 out=$BUILD/testrun/$1 start status=0 result changed=() release=()
  local names=() fallback=() rows beside=() built runner=() least also=() here
  shift 2
  # The crates' test builds that run beside (TESTRUN_BUILT_BESIDE, names
  # with spaces between, mitcad#2886): the runner predicts them light.
  for built in ${TESTRUN_BUILT_BESIDE:-}; do beside+=(--built-beside "$built"); done
  # Their messages, as cargo prints them (mitcad#2906): each crate's tests
  # start as soon as its test binaries are linked.
  [ -z "${TESTRUN_BUILT_BESIDE:-}" ] || beside+=(--cargo-messages "$CARGO_MESSAGES")
  # Their state (mitcad#3025): the runner starts its own run of them only
  # once the group beside has ended, so that the same build never runs
  # twice at once (bundle-dev-255: 13.2 and 9.3 GB together).
  [ -z "${TESTRUN_BUILT_BESIDE:-}" ] || beside+=(--built-beside-phase "$CARGO_PHASE")
  # Through the cluster's test queue (mitcad#2906, queue_up): the runner
  # places its tests by the queue's answers, else on its own.
  [ "$QUEUE" = 0 ] || beside+=(--queue)
  # The build step running beside (TESTRUN_BUILD_GATE, its state file,
  # mitcad#2964): the runner holds the tests that need its outputs until it
  # has passed.
  [ -z "${TESTRUN_BUILD_GATE:-}" ] || beside+=(--build-gate "$TESTRUN_BUILD_GATE")
  # The nodes the UI tests have beside the ctest step (UI_BESIDE_NODES,
  # mitcad#2886): the runner leaves them out, so that its tests never share
  # a node's processors with them.
  for built in ${UI_BESIDE_NODES[@]+"${UI_BESIDE_NODES[@]}"}; do beside+=(--no-node "$built"); done
  # A release gate's ctest step (TESTRUN_RELEASE): the geometry tests by
  # their release fingerprints (RELEASE_ARGS, mitcad#1822).
  [ -z "${TESTRUN_RELEASE:-}" ] || release=(${RELEASE_ARGS[@]+"${RELEASE_ARGS[@]}"})
  if [ -n "${TESTRUN_NAMES:-}" ]; then
    names=(--tests-from "$TESTRUN_NAMES")
    fallback=(--tests-from-file "$TESTRUN_NAMES")
  fi
  [ -z "${TESTRUN_EXPECT:-}" ] || fallback+=(--no-tests=error)
  # The ctests labelled extra-slow (EXTRA_SLOW, mitcad#5264): left out by
  # the runner unless asked for, and by ctest -j with -LE. Only the ctest
  # step runs only them; another step (the corpus) runs its own with the
  # rest when they are asked for.
  local slow=$EXTRA_SLOW slow_args=()
  [ "$name" = ctest ] || [ "$slow" != only ] || slow=add
  case $slow in
    add) slow_args=(--extra-slow) ;;
    only)
      slow_args=(--only-extra-slow)
      fallback+=(-L "$EXTRA_SLOW_LABEL")
      ;;
    *) fallback+=(-LE "$EXTRA_SLOW_LABEL") ;;
  esac
  if [ "$TESTRUN" != off ] && [ -x "$TESTRUN_BIN" ]; then
    start=$(now_us)
    echo "== $name (mitcad-testrun --schedule; build/dev/testrun/$name)"
    mkdir -p "$out"
    : > "$out/status.txt"
    rm -f "$out/release-skipped.tsv"
    # The change's files (since the merge base with the branch it goes to,
    # and what is not committed yet): their tests go into the runner's
    # priority lane (mitcad#790 step 4), so their failures show first.
    if changed_files > "$out/changed.txt" && [ -s "$out/changed.txt" ]; then
      changed=(--changed "$out/changed.txt")
    fi
    runner=("$TESTRUN_BIN" --build "$BUILD" --schedule --out "$out" ${TESTRUN_JOBS:+-j "$TESTRUN_JOBS"}
      ${TESTRUN_CORPUS:+--corpus-children} ${RUNNER_MEMORY[@]+"${RUNNER_MEMORY[@]}"} "${changed[@]}"
      ${release[@]+"${release[@]}"} ${names[@]+"${names[@]}"} ${slow_args[@]+"${slow_args[@]}"})
    # The corpus run on a cluster node (TESTRUN_ON_NODE, mitcad#2995): its
    # runner there runs the tests on that node, without the queue (its
    # socket is this machine's) and the other nodes, with the nodes'
    # profiles; here as below when no node takes it.
    # The node's own memory need and reserve (CORPUS_NODE_LEAST and
    # CORPUS_NODE_RESERVE, mitcad#4615), for its runner and the corpus
    # tests' children there, not this machine's reserve. The memory need
    # from its tests' profiles (corpus_node_least, mitcad#4759), its wait
    # for a node and the queue's hold of one (NODE_WAIT, NODE_QUEUE). The
    # need and the run there by this machine's newer runs and files too
    # (corpus_profiles_also, mitcad#4759).
    status=75
    if [ -n "${TESTRUN_ON_NODE:-}" ] && corpus_spreads; then
      # The corpus tests spread over the nodes (mitcad#4802): this runner,
      # here, places each through the queue (--queue, in beside) as a
      # node-only entry up to CORPUS_NODE_WAIT seconds; their children keep
      # the node's reserve there (the runner's own, as for any test it
      # runs on a node).
      echo "   $name: each test on a node through the cluster's test queue, waiting for one up to" \
        "$CORPUS_NODE_WAIT s (--node-only, mitcad#4802)"
      runner+=(--node-only "$CORPUS_NODE_WAIT")
    elif [ -n "${TESTRUN_ON_NODE:-}" ]; then
      here=$(corpus_profiles_also "$out")
      [ -z "$here" ] || also=(--profiles-also "$here")
      least=$(corpus_node_least ${also[@]+"${also[@]}"} "$@")
      if [ -n "$DYNAMIC" ]; then
        MITCAD_CORPUS_RESERVE=$CORPUS_NODE_RESERVE NODE_LEAST=$least NODE_WAIT=$CORPUS_NODE_WAIT NODE_QUEUE=1 \
          node_try "$name" "$LOGS/$name.log" "${runner[@]}" --no-cluster --no-queue --profiles "$NODE_PROFILES" \
          ${also[@]+"${also[@]}"} --memory-reserve "$CORPUS_NODE_RESERVE" "$@"
      else
        NODE_LEAST=$least NODE_WAIT=$CORPUS_NODE_WAIT NODE_QUEUE=1 \
          node_try "$name" "$LOGS/$name.log" "${runner[@]}" --no-cluster --no-queue --profiles "$NODE_PROFILES" \
          ${also[@]+"${also[@]}"} "$@"
      fi
      status=$?
    fi
    if [ "$status" = 75 ]; then
      status=0
      "${runner[@]}" ${beside[@]+"${beside[@]}"} "$@" > "$LOGS/$name.log" 2>&1 9>&- || status=$?
    fi
    if grep -q '^finished' "$out/status.txt" && [ -f "$out/results.tsv" ]; then
      testrun_lines "$out/results.tsv" "$out/logs" >> "$LOGS/$name.log"
      # The extra-slow tests the runner left out (mitcad#5264), in its line.
      sed -n "s/^testrun: left out: /   $name: left out: /p" "$LOGS/$name.log" | head -n 1
      # The corpus step, passed or not: each f3d designs part's header line
      # from its own log, to standard output only (corpus.out or the check
      # log), not to the step's log, which ctest_rows reads.
      [ "$name" != corpus ] || corpus_part_headers "$out/results.tsv" "$out/logs" "$out/changed.txt"
      # The numbers its tests measured, to standard output only as well.
      measured_lines "$out/logs" "$out/changed.txt"
      result=ok
      # A release gate's run: the geometry tests skipped and the passes kept.
      if [ ${#release[@]} -gt 0 ]; then
        grep '^Release fingerprints' "$out/report.txt" 2> /dev/null | sed 's/^/   /'
      fi
      if [ "$status" != 0 ]; then
        result=FAIL
        sed -n 's/^Results: /   mitcad-testrun: /p' "$out/report.txt"
        sed -n '/The following tests FAILED:/,$p' "$LOGS/$name.log"
        # Each failed test's own lines that name its failures, from its
        # log (the runner's failures.tsv, mitcad#2614), not only its last.
        if [ -f "$out/failures.tsv" ]; then
          awk -F'\t' 'NR > 1 && NF >= 3 {
            printf "   ctest %s (%s): %s\n", $1, toupper(substr($2, 1, 1)) substr($2, 2), $3
          }' "$out/failures.tsv"
        fi
      fi
      # Tests to run and none ran (those a release gate skipped by their
      # fingerprints count as run).
      rows=$(($(wc -l < "$out/results.tsv") - 1))
      if [ -f "$out/release-skipped.tsv" ]; then
        rows=$((rows + $(awk -F'\t' 'NR > 1 && $1 != ""' "$out/release-skipped.tsv" | wc -l)))
      fi
      if [ -n "${TESTRUN_EXPECT:-}" ] && [ "$rows" -le 0 ]; then
        result="FAIL(no tests ran)"
        echo "   mitcad-testrun ran no test, but the step has tests to run (check-logs/$name.log)"
      fi
      record "$name" "$(seconds_since "$start")" "$result"
      [ "$result" = ok ]
      return
    fi
    cp "$LOGS/$name.log" "$LOGS/$name.testrun.log"
    echo "   mitcad-testrun did not finish (exit $status, check-logs/$name.testrun.log): ctest -j $jobs instead"
    tail -n 5 "$LOGS/$name.testrun.log"
    # The fallback's results show beside it, but the runner's failure is
    # one too: its own row fails the check.
    record "$name: mitcad-testrun" "$(seconds_since "$start")" "FAIL(exit $status)"
    result=FAIL
  fi
  # ctest -j needs what the build step beside makes (mitcad#2964): it waits
  # for the build step to end, and runs nothing after it failed.
  if [ -n "${TESTRUN_BUILD_GATE:-}" ]; then
    while [ "$(cat "$TESTRUN_BUILD_GATE" 2> /dev/null)" = running ]; do
      sleep 2
    done
    if [ "$(cat "$TESTRUN_BUILD_GATE" 2> /dev/null)" != ok ]; then
      echo "   the build step did not pass: ctest -j does not run"
      return 1
    fi
  fi
  # Nor does it start the crates' test build beside again while that group
  # still builds (mitcad#3025): it waits for the group's end, and then finds
  # the build done.
  if [ -n "${TESTRUN_BUILT_BESIDE:-}" ]; then
    while step_order_beside_builds "$CARGO_PHASE" && bg_runs cargo-tests; do
      sleep 2
    done
  fi
  take_lock
  step "$name" ctest --preset dev -j "$jobs" ${fallback[@]+"${fallback[@]}"} "$@" && [ "${result:-ok}" = ok ]
}

# Groups of steps in the background beside the next ones (--overlap auto,
# mitcad#872): the lint steps beside the ctest step, the corpus step
# beside the UI tests, so that the machine is loaded from the start rather
# than one step at a time; the crates' test build beside the build step,
# and with cluster nodes the ctest step (then the corpus) beside the UI
# tests (mitcad#2886, tools/check-step-order.sh). A group's table rows and history go into files
# of its own and its output into check-logs/<group>.out, its status (0
# when every step passed) into check-logs/<group>.status; bg_join waits
# for it and adds them to the run's. Only with the test runner, which fits
# its tests into the memory what runs beside leaves (without it the
# corpus holds a test slot of its own).
declare -A BG_PIDS
overlapping() { [ "$OVERLAP" = auto ] && [ "$DRY" = 0 ] && [ "$TESTRUN" != off ] && [ -x "$TESTRUN_BIN" ]; }
# bg_start group function: runs the function in the background.
bg_start() {
  local group=$1
  shift
  : > "$LOGS/$group.rows"
  : > "$LOGS/$group.history"
  : > "$LOGS/$group.status"
  echo "== $group: in the background beside the next steps (check-logs/$group.out)"
  (
    TIMINGS=$LOGS/$group.rows
    HISTORY=$LOGS/$group.history
    FAILED=0
    LOCKED=0
    "$@"
    echo "$FAILED" > "$LOGS/$group.status"
  ) > "$LOGS/$group.out" 2>&1 9>&- &
  BG_PIDS[$group]=$!
}
# bg_join group: waits for the group (if it runs) and adds its output,
# rows and result. Its exit status is in the status file: a `wait -n` of
# the UI step may have reaped the process already.
bg_join() {
  local group=$1 status start pid
  [ -n "${BG_PIDS[$group]:-}" ] || return 0
  start=$(now_us)
  pid=${BG_PIDS[$group]}
  # A `wait -n` of the UI step may have reaped it: then its status file is
  # written and it is gone.
  while kill -0 "$pid" 2> /dev/null; do
    wait "$pid" 2> /dev/null || true
  done
  unset "BG_PIDS[$group]"
  echo "== $group (ran in the background):"
  cat "$LOGS/$group.out"
  cat "$LOGS/$group.rows" >> "$TIMINGS"
  [ "$HISTORY" = /dev/null ] || cat "$LOGS/$group.history" >> "$HISTORY"
  # The time the run waited for it after its own steps (not a step).
  record "wait for $group" "$(seconds_since "$start")" -
  status=$(cat "$LOGS/$group.status" 2> /dev/null)
  [ "$status" = 0 ] || FAILED=1
}
# bg_stop group: stops the group (if it runs) with what it started, when
# the run ends early (the build failed); its output is left in its file.
# Each process before its children (step_order_kill_tree, mitcad#3451): the
# test runner ends before its ssh's, so their end never reads as lost nodes.
bg_stop() {
  local pid=${BG_PIDS[$1]:-}
  [ -n "$pid" ] || return 0
  echo "== $1: stopped (check-logs/$1.out)"
  step_order_kill_tree "$pid"
  wait "$pid" 2> /dev/null
  unset "BG_PIDS[$1]"
}
# bg_runs group: the group runs (was started and has not ended).
bg_runs() {
  local pid=${BG_PIDS[$1]:-}
  [ -n "$pid" ] && kill -0 "$pid" 2> /dev/null
}

# --- The ctest step, defined here: it may start beside the build step
# (mitcad#2964, ctest_beside_build below).
# ctest_wanted: the ctest step runs (wanted, or ctests named in --only).
ctest_wanted() { wanted ctest || [ -n "$(ctest_named)" ]; }
# ctest_step: the ctest step, in the foreground, or in the background beside
# the build step or the UI tests (ctest_queued, ctest_corpus).
ctest_step() {
  ctest_wanted || return 0
  local ctest_list ctest_tests ctest_children ctest_from built_beside="" name gate="" ran_log=/dev/null
  # The crates' test build beside the build step may still be planning
  # (when this step starts beside the build step too, mitcad#2964): its
  # phase decides what the runner is told below.
  while [ "$(cargo_phase_word)" = planning ] && bg_runs cargo-tests; do
    sleep 1
  done
  # The tests to run: the plan's, by name through a file (never one -R
  # expression, mitcad#2579); every test without a plan; none.
  ctest_list=$LOGS/ctest-run.txt
  if ctest_plan; then
    ctest_tests=list
    ctest_names "$ctest_list" || ctest_tests=""
    echo "== ctest: $(grep -c $'\trun\t' "$LOGS/ctest-plan.tsv") of $(wc -l < "$LOGS/ctest-plan.tsv") tests" \
      "run, the others are skipped (check-logs/ctest-plan.tsv)"
    extra_slow_left_out "$LOGS/ctest-plan.tsv"
    category_left_out "$LOGS/ctest-plan.tsv"
    skipped_left_out "$LOGS/ctest-plan.tsv"
  else
    echo "== ctest: no plan (check-logs/ctest-plan.log); every test runs"
    : > "$LOGS/ctest-plan.tsv"
    ctest_tests=all
  fi
  # The build step beside has failed already (mitcad#3451: the planning
  # above may take longer than the build): no test runs against an earlier
  # build's binaries.
  if [ "$DRY" != 1 ] && step_order_build_failed "$BUILD_PHASE"; then
    echo "== ctest: the build step has failed: no test runs (they would run an earlier build)"
    ctest_tests=""
  fi
  if [ "$DRY" = 1 ]; then
    awk -F'\t' '$2 == "run" { print "   would run ctest:" $1 " (" $4 ")" }' "$LOGS/ctest-plan.tsv"
  elif [ -z "$ctest_tests" ]; then
    record ctest 0 skipped
  else
    # The corpus tests outside the corpus group (rvt.corpus, dwg.corpus)
    # import their files in children too: the runner gives them theirs
    # from the files' history (mitcad#875), unless --corpus-jobs fixes them.
    ctest_children=1
    [ -z "$CORPUS_JOBS" ] || ctest_children=""
    ctest_from=""
    [ "$ctest_tests" = all ] || ctest_from=$ctest_list
    # The crates' test builds that run beside since the build step, or
    # ended there (mitcad#2886): the runner predicts them light, so that
    # they start at once and wait on cargo's lock for the rest of that
    # build. One that failed there is not built again in this check
    # (2.12.2026, check pipeline plan G3): the runner reports its rows.
    case $(cargo_phase_word) in
      running | ok | failed)
        built_beside=$(tr '\n' ' ' < "$CARGO_BUILDS")
        echo "== ctest: ${built_beside% } built beside the build step" \
          "($(cargo_phase_word)): the test runner predicts them light (--built-beside)"
        ;;
    esac
    # While the build step runs beside (mitcad#2964): the runner starts only
    # the crates' tests whose test binaries cargo has linked (of crates that
    # do not link the C++ bridge) and holds the others until the build step
    # has passed (--build-gate, tools/testrun/README.md "Tests beside the
    # build step"). A build that fails from here on gates it too: the runner
    # reads "failed" at its first look and starts nothing more (mitcad#3451).
    if step_order_build_gate "$BUILD_PHASE"; then
      gate=$BUILD_PHASE
      echo "== ctest: beside the build step: the crates' tests start as their binaries are linked," \
        "the other tests once the build step has passed (--build-gate)"
    fi
    # The dropped ctests (drop_decide in ctest_plan) are left out here too, in
    # both modes (with a plan, whose rows already skip them, and without one,
    # where every test runs): their file of names (DROP_OUT) beside the
    # corpus group's -E.
    # A crates' test build of its own (the plan named none, a test's fixture
    # brings it) compiles after the lock was freed: at the compile gate's
    # check priority, yielding to the next check's build.
    local on=0 prio
    ! caller_frees_lock || on=1
    prio=$(step_order_test_gate_prio "${MITCAD_GATE_PRIO:-}" "$on")
    MITCAD_GATE_PRIO=$prio \
      TESTRUN_RELEASE=$RELEASE_PASSED TESTRUN_CORPUS=$ctest_children TESTRUN_NAMES=$ctest_from TESTRUN_EXPECT=1 \
      TESTRUN_BUILT_BESIDE=$built_beside TESTRUN_BUILD_GATE=$gate test_step ctest "$CTEST_JOBS" \
      -E "$CORPUS_TESTS" ${DROP_OUT[@]+"${DROP_OUT[@]}"}
    ctest_rows "$LOGS/ctest.log"
    ran_log=$LOGS/ctest.log
    # A release gate's geometry tests that passed with the same fingerprint
    # in an earlier release gate (mitcad#1822): skipped rows.
    if [ -f "$BUILD/testrun/ctest/release-skipped.tsv" ]; then
      awk -F'\t' 'NR > 1 && $1 != "" { print $1 }' "$BUILD/testrun/ctest/release-skipped.tsv" |
        while read -r name; do
          printf '  ctest:%s\t0\tskipped\n' "$name" >> "$TIMINGS"
        done
    fi
    # The passes are kept after a build of this run; the step started
    # beside the build step reads its end from its phase (BUILT is the
    # main shell's).
    if [ "$BUILT" = 1 ] || [ "$(cat "$BUILD_PHASE" 2> /dev/null)" = ok ]; then
      python3 tools/ctest-fingerprints.py record --plan "$LOGS/ctest-plan.tsv" --log "$LOGS/ctest.log" \
        --passed "$CTEST_PASSED" > /dev/null
    fi
  fi
  # The tests left out (not those a fixture brought in after all).
  awk -F'\t' '$2 == "skip" { print $1 }' "$LOGS/ctest-plan.tsv" | while read -r name; do
    if [ -z "$ctest_tests" ] || ! grep -qE "Test +#[0-9]+: +${name//./\\.} " "$LOGS/ctest.log"; then
      printf '  ctest:%s\t0\tskipped\n' "$name" >> "$TIMINGS"
    fi
  done
  # The forced leads of the dropped tests: each one's result, from this run's
  # log only.
  [ "$DRY" = 1 ] || drop_lead_result ctest "$ran_log" ${DROP_FORCED_CTEST[@]+"${DROP_FORCED_CTEST[@]}"}
}

# CTEST_PHASE: "running" while the ctest step runs in the background,
# "ended" once it has ended (ctest_corpus, ctest_queued).
CTEST_PHASE=$LOGS/ctest.phase
# queue_up: whether this check's tests go through the cluster's test queue
# (mitcad#2906, step_order_queued): with the overlap, the test runner and
# --queue auto, when the queue answers (mitcad-testrun --queue-ping,
# check-logs/queue.log). Then QUEUE=1, and the runs of its steps and its UI
# step ask it as one check (MITCAD_QUEUE_CHECK, and MITCAD_QUEUE_SINCE, the
# check's start: the older check's entries are placed first). Asked once
# (QUEUE_ASKED): with the heavy steps on the nodes right after the test
# runner is built, before the crates' test build and the build step start,
# so that they book their nodes through it (mitcad_private#396); else
# before the build step when the ctest step may start beside it
# (mitcad#2964), else after it. The later places reuse the answer.
QUEUE_ASKED=0
queue_up() {
  local overlap=0 answers=0 branch
  QUEUE_ASKED=1
  overlapping && overlap=1
  if [ "$overlap" = 1 ] && [ "$QUEUE_MODE" = auto ] &&
    "$TESTRUN_BIN" --queue-ping > "$LOGS/queue.log" 2>&1; then
    answers=1
  fi
  if ! step_order_queued "$overlap" "$QUEUE_MODE" "$answers"; then
    if [ "$overlap" = 1 ] && [ "$QUEUE_MODE" = auto ]; then
      echo "== the cluster's test queue does not answer (check-logs/queue.log): each step schedules its own tests"
    fi
    return 1
  fi
  QUEUE=1
  branch=$(git -C "$ROOT" rev-parse --abbrev-ref HEAD 2> /dev/null || basename "$ROOT")
  export MITCAD_QUEUE_CHECK=${MITCAD_QUEUE_CHECK:-$branch@$$}
  export MITCAD_QUEUE_SINCE=${MITCAD_QUEUE_SINCE:-$((RUN_START / 1000000))}
  echo "== tests through the cluster's test queue as $MITCAD_QUEUE_CHECK (mitcad#2906): $(head -n 1 "$LOGS/queue.log")"
  # The ping's second line, when the queue decides by other placement rules
  # than this check's runner (mitcad#4054): this check's tests are placed by
  # the queue's rules, not by the runner it runs (mitcad#4946: a pin on trial
  # was read as its rules' result while the queue ran the confirmed pin's).
  local note
  note=$(sed -n 2p "$LOGS/queue.log")
  [ -z "$note" ] || echo "== $note"
}
# ctest_queued: the ctest step in the background beside the build step (from
# the configure on, mitcad#2964) or beside the corpus step and the UI tests,
# all through the queue (mitcad#2906).
ctest_queued() {
  ctest_step
  echo ended > "$CTEST_PHASE"
}
ctest_queued_start() {
  echo running > "$CTEST_PHASE"
  bg_start ctest-corpus ctest_queued
}

# The build step's state for the ctest step beside it (mitcad#2964): none,
# running, ok or failed; the test runner's --build-gate. Written "none"
# first, so that no earlier check's state counts.
BUILD_PHASE=$LOGS/build.phase
echo none > "$BUILD_PHASE"
# The pipeline's phase file (2.12.2026, check pipeline plan G2): the caller
# (a machine's check slots) frees its build lock once this check compiles no
# more, read from here and never from the log's text ("== ctest" came
# before "== build" once the ctest step started beside the build step, and
# the lock was let go a minute into the build). A line
# "<MITCAD_PIPELINE_ID> <phase>" each, the phases in the head of this file.
PIPELINE_PHASE=${MITCAD_PIPELINE_PHASE:-$LOGS/pipeline.phase}
PIPELINE_ID=${MITCAD_PIPELINE_ID:-$$}
: > "$PIPELINE_PHASE"
# When compile-done was marked, for the crates' tests' line (cargo_where).
COMPILE_DONE_AT=$LOGS/compile-done.time
: > "$COMPILE_DONE_AT"
# pipeline_mark phase: appends the phase once, and compile-done when both
# links-done and rust-done are there (from the build step and from the
# crates' test build's group, whichever ends last; under a lock, as both
# may end at once). rust-on-node (the crates' test build placed on a
# cluster node, cargo_early) counts as rust-done for it: that build
# compiles on the node, not on this machine, so the caller frees its lock
# at links-done instead of holding it until the node's build ends (owner
# 20.12.2026: a check held it 26 minutes for a node's build while the
# release waited). So does rust-later (no node took it by the build step's
# end, cargo_later): from then on that build compiles here only at the
# compile gate's check priority, yielding to the next lock holder.
pipeline_mark() {
  local done_now
  done_now=$(
    {
      flock 7
      grep -qx "$PIPELINE_ID $1" "$PIPELINE_PHASE" || echo "$PIPELINE_ID $1" >> "$PIPELINE_PHASE"
      if grep -qx "$PIPELINE_ID links-done" "$PIPELINE_PHASE" &&
        grep -qxE "$PIPELINE_ID rust-(done|on-node|later)" "$PIPELINE_PHASE" &&
        ! grep -qx "$PIPELINE_ID compile-done" "$PIPELINE_PHASE"; then
        echo "$PIPELINE_ID compile-done" >> "$PIPELINE_PHASE"
        date +%H:%M:%S > "$COMPILE_DONE_AT"
        echo 1
      fi
    } 7>> "$PIPELINE_PHASE.lock"
  )
  echo "== pipeline: phase $1 ($(date +%H:%M:%S))"
  [ -z "$done_now" ] || echo "== pipeline: phase compile-done: this check compiles no more on this machine"
}
CTEST_BESIDE_BUILD=0
# ctest_beside_build: with the cluster's test queue, the ctest step in the
# background from the configure on, beside the build step (mitcad#2964,
# step_order_ctest_beside_build): the crates' tests run on the nodes while
# the C++ build runs, each crate's as soon as the crates' test build beside
# (cargo_early) has linked its test binaries; every other test waits for
# the build step to pass (the runner's --build-gate). Only with the
# overlap, the build and ctest steps wanted, the test runner, no release
# gate (its fingerprints read the built tests) and the queue answering. The
# test runner of this checkout is built first (its target alone,
# check-logs/build-runner.log), as the step must run this checkout's
# runner; when it does not build, or the queue does not answer, the ctest
# step starts after the build step as before.
ctest_beside_build() {
  local here=0 release=0 runner=0 queued=0
  cargo_early_wanted && [ "$TESTRUN" != off ] && here=1
  [ -z "$RELEASE_PASSED" ] || release=1
  if [ "$here" = 1 ] && [ "$release" = 0 ] && [ "$TESTRUN_BIN" != "$BUILD/core/mitcad-testrun" ]; then
    # The pinned pipeline's runner (G6, 2.12.2026): built already, nothing to build here.
    echo "== pipeline: runner $TESTRUN_BIN (pinned)"
    runner=1
  elif [ "$here" = 1 ] && [ "$release" = 0 ]; then
    [ -n "$RUNNER_FIRST" ] ||
      echo "== the test runner first, for the ctest step beside the build step (check-logs/build-runner.log)"
    if runner_first; then
      runner=1
    else
      echo "   it did not build: the ctest step starts after the build step (check-logs/build-runner.log)"
    fi
  fi
  # The queue's answer when it was asked already (before the node steps,
  # mitcad_private#396).
  if [ "$runner" = 1 ] && { [ "$QUEUE" = 1 ] || { [ "$QUEUE_ASKED" = 0 ] && queue_up; }; }; then
    queued=1
  fi
  step_order_ctest_beside_build "$here" "$release" "$runner" "$queued" || return 0
  CTEST_BESIDE_BUILD=1
  echo "== ctest: beside the build step through the queue (mitcad#2964)"
  ctest_queued_start
}
# runner_first: the test runner's own target alone, here, before the build
# step (check-logs/build-runner.log), at most once a run: for the ctest step
# beside the build step (mitcad#2964) and for the heavy steps on the
# cluster's nodes, which this checkout's runner starts (mitcad#2995).
# RUNNER_FIRST: ok or failed once tried; ok from the start with a pinned
# pipeline's runner (G6), which is built already.
RUNNER_FIRST=""
[ "$TESTRUN_BIN" = "$BUILD/core/mitcad-testrun" ] || RUNNER_FIRST=ok
runner_first() {
  if [ -z "$RUNNER_FIRST" ]; then
    if cmake --build --preset dev --target cargo-build_mitcad-testrun > "$LOGS/build-runner.log" 2>&1 9>&- &&
      [ -x "$TESTRUN_BIN" ]; then
      RUNNER_FIRST=ok
    else
      RUNNER_FIRST=failed
    fi
  fi
  [ "$RUNNER_FIRST" = ok ]
}
# build_failed: the build step failed: the ctest step beside it is told
# (its runner stops its early tests and starts no more) and given a moment
# to end, then the groups beside the build are stopped; the run ends as
# before.
build_failed() {
  local waited=0
  echo failed > "$BUILD_PHASE"
  while bg_runs ctest-corpus && [ "$waited" -lt 30 ]; do
    sleep 1
    waited=$((waited + 1))
  done
  bg_stop ctest-corpus
  bg_stop cargo-tests
}

# --- Build and lint
# CMake's file API: the targets the ctests' fingerprints follow.
mkdir -p "$BUILD/.cmake/api/v1/query"
touch "$BUILD/.cmake/api/v1/query/codemodel-v2" "$BUILD/.cmake/api/v1/query/toolchains-v1"
# occt_port_note log: what the configure's vcpkg install did with OCCT's
# port (mitcad#4806): built it ("Building opencascade[...]": its port chain
# had no package in vcpkg's binary cache) or restored it ("Installing N/M
# opencascade[...]" alone); nothing when the same package was installed
# already. tools/port-prebuild.sh builds a chain into the cache before.
occt_port_note() {
  local took
  if grep -q '^Building opencascade\[' "$1" 2> /dev/null; then
    took=$(grep -o 'Elapsed time to handle opencascade:[^ ]*: .*' "$1" | tail -n 1 | sed 's/.*: //')
    echo "   configure: OCCT's port chain built here (${took:-?}): vcpkg's binary cache had no package of it (tools/port-prebuild.sh builds a chain before the check)"
  elif grep -q '^Installing [0-9]*/[0-9]* opencascade\[' "$1" 2> /dev/null; then
    echo "   configure: OCCT's port chain restored from vcpkg's binary cache"
  fi
  return 0
}
# The commit this build was last configured at with success, for a later run
# with --configured (configure_done); emptied before each configure.
CONFIGURED_AT=$LOGS/configured
# configure_run: the configure step's command. With --ports-cached vcpkg's
# install gets --only-binarycaching, so that it restores a port from its
# binary cache or fails, and builds none. The option goes in through
# VCPKG_INSTALL_OPTIONS, which vcpkg's toolchain keeps in CMake's cache: it
# is taken out again after the configure, failed or not, the file's time
# kept (Ninja configures again when CMakeCache.txt is newer than its build
# file), so that a configure the build itself starts, or one of an older
# check script, can build a port as before. One that a killed run left there
# goes with the next configure.
configure_run() {
  local cache=$BUILD/CMakeCache.txt only=--only-binarycaching was="" own="" options=() status
  : > "$CONFIGURED_AT"
  [ ${#FRESH[@]} -gt 0 ] || was=$(sed -n 's/^VCPKG_INSTALL_OPTIONS:[A-Z]*=//p' "$cache" 2> /dev/null)
  own=$(tr ';' '\n' <<< "$was" | grep -vxF -e "$only" | paste -s -d ';' -)
  if [ "$PORTS_CACHED" = 1 ]; then
    options=("-DVCPKG_INSTALL_OPTIONS=${own:+$own;}$only")
  elif [ "$own" != "$was" ]; then
    options=("-DVCPKG_INSTALL_OPTIONS=$own")
  fi
  cmake --preset dev ${FRESH[@]+"${FRESH[@]}"} ${options[@]+"${options[@]}"}
  status=$?
  if [ "$PORTS_CACHED" = 1 ] && [ -f "$cache" ]; then
    OWN=$own awk '/^VCPKG_INSTALL_OPTIONS:[A-Z]*=/ { sub(/=.*/, "="); $0 = $0 ENVIRON["OWN"] } { print }' \
      "$cache" > "$cache.new" && touch -r "$cache" "$cache.new" && mv "$cache.new" "$cache" || status=1
  fi
  [ "$status" != 0 ] || git rev-parse HEAD > "$CONFIGURED_AT" 2> /dev/null
  return "$status"
}
# configure_done: --configured was given and the build was configured at the
# commit that is checked out now.
configure_done() {
  local at="" head
  [ "$CONFIGURED" = 1 ] && [ -f "$BUILD/build.ninja" ] || return 1
  read -r at 2> /dev/null < "$CONFIGURED_AT"
  head=$(git rev-parse HEAD 2> /dev/null) && [ -n "$at" ] && [ "$at" = "$head" ]
}
if wanted configure && configure_done; then
  echo "== pipeline: configure: done before this run (--configured)"
  record configure 0 skipped
elif wanted configure; then
  [ "$CONFIGURED" = 0 ] || echo "== pipeline: configure: not done at this commit yet: it runs here"
  step configure configure_run || { echo "configure failed"; exit 1; }
  occt_port_note "$LOGS/configure.log"
fi
# The documentation tests (mitcad#3884, 8.12.2026): a scoped check runs none
# (MITCAD_DOCTEST_PACKAGES=none, core/cargo-tests.cmake's doc mode skips
# them), only --full runs them for every crate. cargo test --doc over a
# subset of the workspace resolves other features than the test build and
# compiled about a hundred units, mitcad_model among them, a second time;
# the few doc examples of core/ are covered by their crates' own tests. A
# documentation test named in --only (ctest:core.doctests) still runs every
# crate's.
if [ "$FULL" = 0 ] && [ "$DRY" = 0 ] && { wanted ctest || [ -n "$(ctest_named)" ]; }; then
  if ctest_named | grep -q '^core\.doctests'; then
    echo "== pipeline: doctests: every crate's (named in --only)"
  else
    MITCAD_DOCTEST_PACKAGES=none
    export MITCAD_DOCTEST_PACKAGES
    echo "== pipeline: doctests: skipped (a scoped check runs none; --full runs them)"
  fi
fi
# The crates' test build beside the build step (mitcad#2886): its state
# (none, planning, running, ok, failed) and the builds it runs, a name a
# line, for the ctest step.
CARGO_PHASE=$LOGS/cargo-tests.phase
CARGO_BUILDS=$LOGS/cargo-tests.builds
# Its messages as cargo prints them (core/cargo-tests.cmake's
# MITCAD_CARGO_MESSAGES, mitcad#2906): the ctest step's runner reads them
# (--cargo-messages) and starts each crate's tests once its test binaries
# are linked; emptied here, so that no earlier check's messages count.
CARGO_MESSAGES=$LOGS/cargo-messages
mkdir -p "$CARGO_MESSAGES"
: > "$CARGO_MESSAGES/debug.json"
: > "$CARGO_MESSAGES/release.json"
echo none > "$CARGO_PHASE"
: > "$CARGO_BUILDS"
# cargo_phase_word: the state's first word. While it builds the state is
# "planning <pid>" or "running <pid>" (2.12.2026): the process of the group,
# so that the test runner can tell a group that was killed without writing
# its end from one that still builds (--built-beside-phase).
cargo_phase_word() {
  local word=""
  read -r word _ 2> /dev/null < "$CARGO_PHASE"
  echo "$word"
}
# cargo_early: the crates' test builds the ctest plan runs (core.cargo_build,
# core.cargo_build_release; the plan as the ctest step makes it, looked at
# ahead into check-logs/cargo-tests-plan.tsv), the ctests themselves (their
# command, arguments and environment), beside the build step. They need
# only the configure, nothing the build makes: no crate they build has a
# build script or links the bridge or OCCT (mitcad-ffi is not among their
# packages). Their own cargo jobs (cargo_jobs_default with the reserve left
# to the machine first, as the free budget does, and one job per 7 GiB,
# step_order_early_job_mib: one rustc of mitcad-model takes about 7 GB,
# and at 3 GiB a job the group peaked at 13.2 GB beside the build's 19.5,
# mitcad#3025; MITCAD_CARGO_JOB_MIB changes it as it does the check's
# jobs) and, in the check's slice, a scope of their own with that many
# times as much as its memory limit, so that going over it stops only
# them. The ctest step's core.cargo_build starts only once this group has
# ended (mitcad#3025: the runner holds it, --built-beside-phase; ctest -j
# waits for it) and then finds the build done (the runner predicts it
# light, --built-beside). A failure is no row of its own: the ctest step
# builds again and its row reports it, as before; the row here only gives
# the time (-).
# With the heavy steps on the nodes and a caller that frees its lock on the
# phase file (CARGO_LATER 1) this build never holds that lock (22.12.2026:
# in 20 of 34 checks no node took it within 60 s, it compiled here and held
# the lock, though in 18 of them a node had the room minutes later; without
# such a caller, in a release or a run by hand, it still waits
# STEP_NODE_WAIT for a node and then compiles beside the build step):
#   - it asks for a node for as long as the build step runs
#     (cargo_ask_node); one that takes it marks rust-on-node;
#   - when none has by the build step's end, the main shell marks rust-later
#     beside links-done (cargo_later), the lock is free, and only then is
#     this build told of that end (build_passed) and runs here at the
#     compile gate's check priority;
#   - when its node is lost it is built here so too, at once.
# CARGO_WHERE: where it compiled, for the check's one line on it
# (cargo_where).
CARGO_WHERE=$LOGS/cargo-tests.where
: > "$CARGO_WHERE"
# cargo_node_taken: a node has the crates' test build: its name in
# CARGO_NODE, the seconds it was waited for in CARGO_WAITED, the phase
# rust-on-node marked. Read from the runner's "on <host> (" line, written
# live into the node step's log before the build starts there.
CARGO_NODE=""
CARGO_WAITED=0
CARGO_ASKED=0
cargo_node_taken() {
  [ -z "$CARGO_NODE" ] || return 0
  CARGO_WAITED=$((SECONDS - CARGO_ASKED))
  CARGO_NODE=$(step_order_on_node "$LOGS/cargo-tests.node-step.log")
  [ -n "$CARGO_NODE" ] || return 1
  pipeline_mark rust-on-node
}
# cargo_ask_node command...: the crates' test build on a node (node_try),
# asked for until one takes it or the build step has ended. One request
# waits all that time (CARGO_NODE_WAIT), so that the queue goes on holding a
# node for it; it is stopped at the build step's end (the queue forgets a
# request whose process is gone). One that ends sooner without a node (the
# switch off, an older runner) is made again after 10 s. A build step that
# has ended already gets one request that does not wait, and with CARGO_LATER
# 0 there is one request of STEP_NODE_WAIT. Returns the command's status, or
# 75: no node took it (CARGO_NODE empty) or its node was lost.
cargo_ask_node() {
  local asker status secs last stopped log=$LOGS/cargo-tests.node-step.log
  CARGO_NODE=""
  CARGO_ASKED=$SECONDS
  while ! step_order_build_failed "$BUILD_PHASE"; do
    secs=$CARGO_NODE_WAIT
    last=0
    stopped=0
    if [ "$CARGO_LATER" = 0 ]; then
      secs="" # node_try's own: STEP_NODE_WAIT
      last=1
    elif step_order_build_over "$BUILD_PHASE"; then
      secs=0
      last=1
    fi
    : > "$log"
    NODE_WAIT=$secs node_try cargo-tests "$LOGS/cargo-tests.log" "$@" &
    asker=$!
    while kill -0 "$asker" 2> /dev/null; do
      cargo_node_taken && break
      if [ "$last" = 0 ] && step_order_build_over "$BUILD_PHASE"; then
        stopped=1
        step_order_kill_tree "$asker"
        break
      fi
      sleep 1
    done
    wait "$asker" 2> /dev/null
    status=$?
    # A node may have taken it since the last look.
    cargo_node_taken
    if [ "$stopped" = 1 ]; then
      sed "s/^mitcad-testrun --step-on-node: /   cargo-tests: /" "$log"
      return 75
    fi
    if [ -n "$CARGO_NODE" ] || [ "$status" != 75 ]; then
      return "$status"
    fi
    [ "$last" = 0 ] || return 75
    step_order_build_over "$BUILD_PHASE" || sleep 10
  done
  return 75
}
# cargo_later: the build step has passed and no node has the crates' test
# build yet: marks rust-later, after which it compiles here only at the
# compile gate's check priority, so the caller's lock is free now. In the
# main shell, so that neither a plan still being made nor the group's next
# look holds the lock. CARGO_LATER: 1 when the group started with the node
# steps on (NODE_STEPS) and a caller that frees its lock (caller_frees_lock).
CARGO_LATER=0
cargo_later() {
  [ "$CARGO_LATER" = 1 ] || return 0
  grep -qxE "$PIPELINE_ID rust-(done|on-node)" "$PIPELINE_PHASE" 2> /dev/null || pipeline_mark rust-later
}
# build_passed: the build step has passed: its phases are marked first, and
# only then the steps beside it are told (BUILD_PHASE). cargo_ask_node goes
# on asking for a node until that file says so, so the crates' test build
# starts here only after rust-later; told before the marks, a build that
# finds everything fresh ended first and marked rust-done in its place
# (mitcad#6847).
build_passed() {
  pipeline_mark links-done
  cargo_later
  echo ok > "$BUILD_PHASE"
}
# cargo_where: the check's one line on the crates' test build: where it
# compiled, how long it waited for a node, and when and by which phases the
# caller's lock ended (compile-done).
cargo_where() {
  local at phases
  [ -s "$CARGO_WHERE" ] || return 0
  at=$(cat "$COMPILE_DONE_AT" 2> /dev/null)
  phases=$(step_order_phases_to_done "$PIPELINE_PHASE" "$PIPELINE_ID")
  echo "== pipeline: crates' tests: $(cat "$CARGO_WHERE"); the lock's end: compile-done at ${at:-no time} (${phases:-no phase})"
}
cargo_early() {
  local start builds=() jobs per cap regex status scope=() cgroup=none on_node gate_prio gate_hold where
  local memory=$LOGS/cargo-tests-memory.txt summary seconds units
  per=$(step_order_early_job_mib "${MITCAD_CARGO_JOB_MIB:-}")
  start=$(now_us)
  echo "planning $BASHPID" > "$CARGO_PHASE"
  if ctest_plan cargo-tests-plan; then
    mapfile -t builds < <(step_order_cargo_builds "$LOGS/cargo-tests-plan.tsv")
  else
    # Without a plan the ctest step runs every test.
    builds=(core.cargo_build core.cargo_build_release)
  fi
  if [ ${#builds[@]} -eq 0 ]; then
    echo none > "$CARGO_PHASE"
    echo "== cargo-tests: the ctest plan runs no crates' test build"
    record "cargo-tests (beside the build)" 0 skipped
    echo "none beside the build step (the ctest plan names no build of them; one the ctest step makes yields to the next check's)" > "$CARGO_WHERE"
    pipeline_mark rust-done
    return 0
  fi
  jobs=$(cargo_jobs_default "${RESERVE_MIB:-0}" "$per")
  cap=$((jobs * per))
  # Under the compile gate (G1, 2.12.2026) cargo runs the cores' jobs and
  # the gate counts their memory; the group's own limit is the gate's budget.
  if [ -n "$GATE_BUDGET_MIB" ]; then
    jobs=$CARGO_BUILD_JOBS
    cap=$GATE_BUDGET_MIB
  fi
  if [ -n "${MITCAD_CHECK_SLICE:-}" ]; then
    scope=(systemd-run --user --scope --quiet --slice="$MITCAD_CHECK_SLICE" -p MemoryMax="${cap}M"
      -p MemorySwapMax=0 --)
    # tools/scope-memory.sh reads the scope it runs in (mitcad#3010).
    cgroup=""
  fi
  regex=$(printf '%s|' "${builds[@]}" | sed 's/\./\\./g; s/|$//')
  printf '%s\n' "${builds[@]}" > "$CARGO_BUILDS"
  echo "running $BASHPID" > "$CARGO_PHASE"
  # Through tools/scope-memory.sh (mitcad#3010): the build's own time and,
  # in its scope, its memory (memory.peak with the page cache, and the
  # largest working set, as the test runner measures a test) into
  # check-logs/cargo-tests-memory.txt; without a scope only the time
  # (SCOPE_MEMORY_CGROUP=none: not the check's own cgroup).
  : > "$memory"
  # On a cluster node when one takes it (mitcad#2995): with the run's cargo
  # jobs (the reserve above is this machine's), which the runner keeps
  # within the step's memory limit there; the ctest step's builds of the
  # same profiles here wait for it on the build's lock
  # (core/cargo-tests.cmake), as on cargo's when it runs here. There only
  # its time is measured (SCOPE_MEMORY_CGROUP=none).
  status=75
  on_node=0
  if [ "$NODE_STEPS" = 1 ]; then
    echo "== cargo-tests: ${builds[*]} beside the build, on a cluster node, asked for while the build step runs" \
      "(check-logs/cargo-tests.log)"
    # A job per 2 GiB there, not the runner's 3: a node's limit of 13 GiB gave
    # 4 jobs on 20 threads, while a crate's test build takes about 1 GiB
    # (median of the largest: 983 MiB; six take 5 to 7 GiB). By the crates'
    # own times and peaks 6 jobs end 1.8 minutes sooner and need no more at
    # once than 4 do.
    MITCAD_CARGO_JOB_MIB=${MITCAD_CARGO_JOB_MIB:-2048} cargo_ask_node env MITCAD_CARGO_MESSAGES="$CARGO_MESSAGES" \
      SCOPE_MEMORY_CGROUP=none bash "$PIPE/tools/scope-memory.sh" "$memory" \
      ctest --preset dev --output-on-failure -R "^($regex)\$"
    status=$?
    [ "$status" = 75 ] || on_node=1
    # The build step failed meanwhile: the run ends, nothing is built.
    if [ "$status" = 75 ] && step_order_build_failed "$BUILD_PHASE"; then
      echo failed > "$CARGO_PHASE"
      echo "== cargo-tests: the build step failed: not built"
      return 0
    fi
  fi
  # The compile gate's priority of a build here: the check's own beside the
  # build step. After a lost node (rust-on-node) or with none by the build
  # step's end (rust-later) the lock is free from links-done on: the next
  # lock holder compiles, so this build yields to it (MITCAD_GATE_PRIO=check)
  # and starts nothing while a release hold of the machine's compile gate is
  # valid (MITCAD_GATE_HOLD_WAIT=1).
  gate_prio=${MITCAD_GATE_PRIO:-}
  gate_hold=${MITCAD_GATE_HOLD_WAIT:-}
  where="compiled here beside the build step (no heavy step goes to a node)"
  if [ "$on_node" = 1 ]; then
    where="compiled on ${CARGO_NODE:-a node}, which took it after $CARGO_WAITED s"
  elif [ -n "$CARGO_NODE" ] || [ "$CARGO_LATER" = 1 ]; then
    gate_prio=check
    gate_hold=1
    if [ -n "$CARGO_NODE" ]; then
      where="compiled here at the compile gate's check priority ($CARGO_NODE took it after $CARGO_WAITED s and was lost)"
    else
      where="compiled here at the compile gate's check priority (no node took it in $CARGO_WAITED s, until the build step had ended)"
    fi
    echo "== cargo-tests: $where"
  elif [ "$NODE_STEPS" = 1 ]; then
    where="compiled here beside the build step (no node took it in $CARGO_WAITED s)"
  fi
  echo "$where" > "$CARGO_WHERE"
  if [ "$status" = 75 ]; then
    echo "== cargo-tests: ${builds[*]} beside the build, $jobs cargo jobs${scope[*]:+, within ${cap}M}" \
      "(check-logs/cargo-tests.log)"
    MITCAD_GATE_PRIO=$gate_prio MITCAD_GATE_HOLD_WAIT=$gate_hold \
      CARGO_BUILD_JOBS=$jobs MITCAD_CARGO_MESSAGES=$CARGO_MESSAGES SCOPE_MEMORY_CGROUP=$cgroup ${scope[@]+"${scope[@]}"} \
      bash "$PIPE/tools/scope-memory.sh" "$memory" \
      ctest --preset dev --output-on-failure -R "^($regex)\$" > "$LOGS/cargo-tests.log" 2>&1 9>&-
    status=$?
  fi
  if [ "$status" = 0 ]; then
    echo ok > "$CARGO_PHASE"
    echo "   ok: the ctest step finds them built"
  else
    echo failed > "$CARGO_PHASE"
    echo "$where; it failed" > "$CARGO_WHERE"
    # One owner of the build (2.12.2026, check pipeline plan G3): after a
    # failure or a kill here the ctest step does not build it again in this
    # check (on 2.12. a rebuild under the same memory pressure was killed
    # three times); its row reports it, and the runner runs the tests of the
    # crates it linked (cargo goes on after one that does not compile).
    echo "   failed (exit $status): not built again in this check; the ctest step's row reports it"
    tail -n 20 "$LOGS/cargo-tests.log"
  fi
  record "cargo-tests (beside the build)" "$(seconds_since "$start")" -
  # The build's own row (from its start, without the planning before it),
  # its memory in the name, so that the table's columns stay step, seconds
  # and result ("-": the ctest step's row reports a failure).
  summary=$(scope_memory_summary "$memory")
  seconds=$(scope_memory_value "$memory" seconds)
  if [ -n "$summary" ]; then
    echo "   memory: $summary (peak: the scope's memory.peak, page cache included;" \
      "working set: without the page cache, sampled each second; check-logs/cargo-tests-memory.txt)"
  elif [ "$on_node" = 1 ]; then
    summary="memory not measured (it ran on a cluster node)"
  elif [ ${#scope[@]} -eq 0 ]; then
    summary="memory not measured (no scope of its own: the check runs without its slice)"
  else
    summary="memory not measured (its scope has no cgroup v2 memory files)"
  fi
  # What it compiled (mitcad#3010), from cargo's messages: so the table
  # tells a full rebuild (every own unit built) and a cold one (the
  # dependencies too) from a partial one, whose time and memory compare
  # with neither.
  units=$(scope_memory_cargo_units "$CARGO_MESSAGES/debug.json" "$CARGO_MESSAGES/release.json")
  if [ -n "$units" ]; then
    echo "   units: $units (the rest fresh; check-logs/cargo-messages)"
    summary="$summary; $units"
  fi
  record "  cargo-tests build: $summary" "${seconds:--}" -
  pipeline_mark rust-done
}
# build_place: where the build step runs (22.12.2026). MITCAD_BUILD_ROOM, a
# command of the machine, is asked once, right before the step: 0, there is
# room here, so the step runs here at once (BUILD_NODE_STEPS 0) with the C++
# compiles and the other crates still spread over the nodes; 1, the room is
# taken; anything else, it cannot tell. In both a node is asked first as
# before. Its first line is the reason (BUILD_WHY). A node's own limit fits
# little beside the two largest crates, so its build step waits longer.
BUILD_NODE_STEPS=0
BUILD_WHY=""
build_place() {
  local status
  BUILD_NODE_STEPS=$NODE_STEPS
  BUILD_WHY=""
  if [ "$NODE_STEPS" != 1 ]; then
    BUILD_WHY="no heavy step goes to a node"
    return 0
  fi
  [ -n "${MITCAD_BUILD_ROOM:-}" ] || return 0
  BUILD_WHY=$("$MITCAD_BUILD_ROOM" 2> /dev/null 9>&-)
  status=$?
  BUILD_WHY=${BUILD_WHY%%$'\n'*}
  case $status in
    0) BUILD_NODE_STEPS=0 ;;
    1) ;;
    *) BUILD_WHY="the room here is unknown: MITCAD_BUILD_ROOM ended with $status" ;;
  esac
  return 0
}
# build_where start_us result: the check's one line on the build step: where
# it ran and why, its seconds, when it started (seconds since the epoch, as
# a caller compares builds by it), and what it compiled.
build_where() {
  local where=here node="" why=$BUILD_WHY cxx crates
  if [ "$BUILD_NODE_STEPS" = 1 ]; then
    node=$(sed -n 's/^mitcad-testrun --step-on-node: on \([^ ]*\) (.*/\1/p' "$LOGS/build.node-step.log" 2> /dev/null | tail -n 1)
    if [ "$NODE_STEP_RAN" = node ]; then
      where="on ${node:-a node}"
    elif [ -n "$node" ]; then
      why="${why:+$why; }$node took it and was lost"
    else
      why="${why:+$why; }no node took it"
    fi
  fi
  cxx=$(grep -cE '^\[[0-9]+/[0-9]+\] Building (C|CXX) object ' "$LOGS/build.log" 2> /dev/null)
  crates=$(grep -cE '^ *Compiling ' "$LOGS/build.log" 2> /dev/null)
  echo "== pipeline: build step: $where${why:+ ($why)}, $2 in $(seconds_since "$1") s from $(($1 / 1000000));" \
    "compiled ${cxx:-0} C++ objects, ${crates:-0} crates"
}
# With the overlap, a build step and a ctest step that runs.
cargo_early_wanted() {
  [ "$OVERLAP" = auto ] && [ "$DRY" = 0 ] && wanted build && { wanted ctest || [ -n "$(ctest_named)" ]; }
}
if wanted build; then
  # The heavy steps on the cluster's nodes (mitcad#2995) are started by this
  # checkout's runner, built here first: an older build's runner would be
  # replaced by the build step under the steps it runs (a pinned pipeline's
  # runner, MITCAD_TESTRUN_BIN, is built already). Without it they run here.
  if [ "$NODE_STEPS_MODE" = auto ] && [ "$DRY" = 0 ] && cluster_switched_on; then
    [ -n "$RUNNER_FIRST" ] ||
      echo "== the test runner first, for the heavy steps on the cluster's nodes (check-logs/build-runner.log)"
    if runner_first; then
      node_steps_check
      # The heavy steps book their nodes through the cluster's test queue
      # (mitcad_private#396), so it is asked before they start: the crates'
      # test build below starts in the background with what it says.
      if [ "$NODE_STEPS" = 1 ] && [ "$QUEUE_ASKED" = 0 ]; then
        queue_up || :
      fi
    else
      echo "   it did not build: the build and the crates' test build run here (check-logs/build-runner.log)"
    fi
  fi
  if cargo_early_wanted; then
    [ "$NODE_STEPS" = 0 ] || ! caller_frees_lock || CARGO_LATER=1
    bg_start cargo-tests cargo_early
  else
    # No crates' test build beside the build: the ctest step's own, if any,
    # compiles under the gate.
    pipeline_mark rust-done
  fi
  # With the queue, the ctest step beside the build step (mitcad#2964),
  # which reads the build step's state.
  echo running > "$BUILD_PHASE"
  ctest_beside_build
  # Here when this machine has the room for it (build_place), else on a
  # cluster node when one takes it (mitcad#2995, node_step), else here.
  build_place
  build_start=$(now_us)
  NODE_STEPS=$BUILD_NODE_STEPS node_step build cmake --build --preset dev || {
    build_where "$build_start" failed
    echo "build failed"
    pipeline_mark build-failed
    build_failed
    exit 1
  }
  build_where "$build_start" ok
  build_passed
  BUILT=1
  # The build is to be warning-free (what it compiled, that is). vcpkg's
  # note that a port has many files (the OCCT port's patches) is not
  # about the code; it shows whenever vcpkg hashes the port again.
  warnings=$(grep -E '(^| )warning(\[[^]]*\])?: ' "$LOGS/build.log" |
    grep -vc 'files. Hashing these contents may take a long time')
  if [ "$warnings" -gt 0 ]; then
    grep -E '(^| )warning(\[[^]]*\])?: ' "$LOGS/build.log" |
      grep -v 'files. Hashing these contents may take a long time' | head -20
    record "build warnings" - "FAIL($warnings)"
  fi
else
  # No build step: nothing of this check compiles here but what the gate
  # takes (G2).
  pipeline_mark links-done
  pipeline_mark rust-done
fi
# The heavy steps from here on (clippy, the corpus run) on the cluster's
# nodes with the runner the build made, or the one there is (mitcad#2995).
node_steps_check
# clippy's own target directory, kept with the build (the sync scripts
# remove anything else that is not in the working tree); where the build
# keeps cargo's builds in a persistent folder (MITCAD_CARGO_TARGET_DIR:
# build/dev/cargo links into it, as in the release builds, whose build
# folder starts fresh), beside them there, so that clippy does not check
# every crate from nothing in each release (52 s in 0.33.0's).
CLIPPY_DIR=$BUILD/clippy
if [ -L "$BUILD/cargo" ] && cargo_link=$(readlink -f "$BUILD/cargo"); then
  CLIPPY_DIR=$(dirname "$cargo_link")/clippy
fi
lint() {
  if wanted fmt; then
    step fmt cargo fmt --manifest-path core/Cargo.toml --all --check
  fi
  # The places of all crates in one run, red at any lint: tools/clippy-all.py
  # (tested by repo.check-clippy-all).
  local clippy=(env CARGO_TARGET_DIR="$CLIPPY_DIR" python3 -I "$PIPE/tools/clippy-all.py" core/Cargo.toml)
  if wanted clippy && [ -n "${MITCAD_NODE_STEP:-}" ] && [ -f "$MITCAD_NODE_STEP" ]; then
    # On a cluster node (2.12.2026, check pipeline plan D2): clippy was a
    # third compile of mitcad-model on this machine (7.7 GB) beside the next
    # check's build; with no node free, here under the compile gate.
    local clippy_cmd
    clippy_cmd="cd $(printf %q "$ROOT") && $(printf '%q ' "${clippy[@]}")"
    echo "== pipeline: clippy on a cluster node (MITCAD_NODE_STEP; here under the gate when no node takes it)"
    step clippy bash "$MITCAD_NODE_STEP" --tree "$ROOT" --wait-min 10 --gate-mib 8192 \
      --fallback "$clippy_cmd" "$clippy_cmd"
  elif wanted clippy; then
    # Without MITCAD_NODE_STEP: on a cluster node when one takes it
    # (mitcad#2995, node_step), else here.
    node_step clippy "${clippy[@]}"
  fi
  if wanted deps; then
    step deps tools/check-dependencies.sh
  fi
  # The user guide's table of contents against its chapters' headings
  # (mitcad#1032): the script's self-test, then the guide. Each guide file's
  # size is the ctest repo.guide-size (mitcad#5699).
  if wanted guide; then
    step guide guide_contents
  fi
  if wanted root-compile; then
    root_compile
  fi
}
guide_contents() {
  python3 tools/check-guide-contents.py --self-test && python3 tools/check-guide-contents.py
}
# root_compile: the C++ files the change touches (with --full every source
# file of geometry/, core/cpp/ and app/) compiled with the Linux release's
# build root's older GCC, -fsyntax-only (tools/check-root-compile.py,
# mitcad#1551): code the host's newer compiler accepts and the release's
# refuses fails here, not in the release. A skipped row, with the reason
# printed, where it cannot tell (no MITCAD_LINUX_BUILD_ROOT, a build
# compiler that is not GCC or not newer than the root's, as inside the
# root itself). With them OCCT's files that changed port patches touch
# (mitcad#7334).
root_compile() {
  local start status result all=()
  start=$(now_us)
  echo "== root-compile"
  # A check that leaves the twice-daily tests out compiles each changed header
  # once, not every file that includes one (nearly all of them in a bundle).
  # A checked tree from before the option compiles them all.
  if [ "$FULL" != 0 ]; then
    all=(--all)
  elif [ -n "$CATEGORIES" ] && [[ ",$CATEGORIES," != *",twice-daily,"* ]] &&
    grep -q -e --header-users tools/check-root-compile.py; then
    all=(--header-users one)
  elif [ -z "$CATEGORIES" ] && [ -n "${MITCAD_PIPELINE_PHASE:-}" ]; then
    # The check machine's check of every category compiles every file: what
    # the bundles since the last one left out is on the target branch by now,
    # so this tree's own changes do not name it.
    all=(--all)
  fi
  python3 tools/check-root-compile.py --build "$BUILD" ${all[@]+"${all[@]}"} \
    > "$LOGS/root-compile.log" 2>&1 9>&-
  status=$?
  case $status in
    0) result=ok ;;
    77)
      result=skipped
      echo "   $(tail -n 1 "$LOGS/root-compile.log")"
      ;;
    *)
      result=FAIL
      tail -n 60 "$LOGS/root-compile.log"
      ;;
  esac
  record root-compile "$(seconds_since "$start")" "$result"
}
# Beside the ctest step when it runs (--overlap auto), else before it.
if overlapping && { wanted ctest || [ -n "$(ctest_named)" ]; } &&
  { wanted fmt || wanted clippy || wanted deps || wanted guide || wanted root-compile; }; then
  bg_start lint lint
else
  lint
fi

# --- Tests, under the test lock
# (ctest_wanted and ctest_step are above the build step: the ctest step may
# start beside it, mitcad#2964.)

# corpus_run: the corpus group's tests (the fingerprint of their sources
# in `fingerprint`, kept when they pass in a run that built).
corpus_run() {
  local tests_given jobs_given corpus_runner corpus_at_once on_node=""
  [ -n "$fingerprint" ] || fingerprint=$(corpus_fingerprint)
  # On a cluster node when one takes it (mitcad#2995, test_step).
  [ "$NODE_STEPS" = 0 ] || on_node=1
  tests_given=$CORPUS_TESTS_AT_ONCE
  jobs_given=$CORPUS_JOBS
  corpus_plan
  # With the test runner and no --corpus-jobs, the runner plans each
  # corpus test's children from its files' history (mitcad#832,
  # tools/testrun/README.md "Corpus tests"): within the machine's cores
  # and the run's memory budget, a long test more, a short one fewer,
  # each child's memory limit from its test's largest file. The fixed
  # plan above is for the tests without that history, and for ctest -j.
  corpus_runner=""
  corpus_at_once=$CORPUS_TESTS_AT_ONCE
  if [ "$TESTRUN" != off ] && [ -x "$TESTRUN_BIN" ] && [ -z "$jobs_given" ]; then
    corpus_runner=1
    corpus_at_once=$tests_given
    echo "== corpus: children per test from the files' history (mitcad-testrun --corpus-children);" \
      "without one $CORPUS_JOBS files each at once, $CORPUS_MEMORY each${tests_given:+, $tests_given tests at once}"
  else
    echo "== corpus: $CORPUS_TESTS_AT_ONCE tests at once, $CORPUS_JOBS files each at once, $CORPUS_MEMORY each"
  fi
  # The runner takes the tests at once as its most when they are fixed
  # (a test's children are within its own scope's limit).
  # The selection corpus_step made (CORPUS_SELECT: the group without its
  # dropped tests, or only the forced leads); a pass is kept only when the
  # whole group ran (CORPUS_KEEP).
  if MITCAD_CORPUS_JOBS=$CORPUS_JOBS MITCAD_CORPUS_MEMORY=$CORPUS_MEMORY MITCAD_CORPUS_TIMEOUT=$CORPUS_TIMEOUT \
    TESTRUN_JOBS=$corpus_at_once TESTRUN_CORPUS=$corpus_runner TESTRUN_ON_NODE=$on_node \
    test_step corpus "$CORPUS_TESTS_AT_ONCE" "${CORPUS_SELECT[@]}" &&
    [ "$BUILT" = 1 ]; then
    if [ "$CORPUS_KEEP" = 1 ]; then
      mkdir -p "$(dirname "$CORPUS_PASSED")"
      echo "$fingerprint" >> "$CORPUS_PASSED"
    else
      echo "== corpus: no pass is kept: the group did not run whole (test drop)"
    fi
  fi
  ctest_rows "$LOGS/corpus.log" 0
  drop_lead_result corpus "$LOGS/corpus.log" ${DROP_FORCED_CORPUS[@]+"${DROP_FORCED_CORPUS[@]}"}
}

# corpus_all_dropped: no test of the corpus group is left once the dropped
# ones are (ctest's listing of the build; when it cannot tell, some are).
corpus_all_dropped() {
  local total
  drop_corpus_dropped || return 1
  total=$(ctest --test-dir "$BUILD" -N -R "$CORPUS_TESTS" "${DROP_OUT[@]}" 2> /dev/null |
    sed -n 's/^Total Tests: \([0-9]*\)$/\1/p')
  [ "$total" = 0 ]
}

# corpus_step [here]: the corpus step, in the background beside the UI tests
# (--overlap auto), or with "here" where it is called (in the ctest step's
# group, itself in the background beside the UI tests).
#
# The dropped tests (drop_decide): left out of the group (DROP_OUT), and no pass is
# kept while one is; a forced corpus lead runs the step whatever its
# fingerprint, and in an --only run without "corpus" only the leads run.
corpus_step() {
  local leads_only=""
  drop_decide corpus
  if ! wanted corpus; then
    drop_corpus_forced || return 0
    leads_only=1
  fi
  fingerprint=""
  CORPUS_SELECT=(-R "$CORPUS_TESTS")
  CORPUS_KEEP=1
  if [ -n "$leads_only" ]; then
    CORPUS_SELECT=(-R "$(drop_corpus_leads)")
    CORPUS_KEEP=0
    echo "== corpus: only the forced leads of the dropped tests: ${DROP_FORCED_CORPUS[*]}"
  elif [ ${#DROP_OUT[@]} -gt 0 ]; then
    CORPUS_SELECT+=("${DROP_OUT[@]}")
    ! drop_corpus_dropped || CORPUS_KEEP=0
  fi
  if [ "$CORPUS" = never ]; then
    record corpus 0 skipped
    [ "$DRY" = 1 ] || drop_lead_result corpus /dev/null ${DROP_FORCED_CORPUS[@]+"${DROP_FORCED_CORPUS[@]}"}
  elif [ -z "$leads_only" ] && [ ${#DROP_FORCED_CORPUS[@]} -eq 0 ] && corpus_all_dropped; then
    echo "== corpus: every test of the group is dropped (test drop): none runs"
    record corpus 0 skipped
  elif [ "$CORPUS" = auto ] && [ ${#DROP_FORCED_CORPUS[@]} -eq 0 ] && fingerprint=$(corpus_fingerprint) &&
    grep -qxF "$fingerprint" "$CORPUS_PASSED" 2> /dev/null; then
    echo "== corpus: skipped, its sources and corpora are those of a run that passed"
    record corpus 0 skipped
  elif [ "$DRY" = 1 ]; then
    echo "== corpus: would run"
  elif overlapping && [ "${1:-}" != here ]; then
    # Beside the UI tests (--overlap auto); joined before they run alone.
    bg_start corpus corpus_run
  else
    corpus_run
  fi
}

# ctest_corpus: the ctest step and then the corpus step, in the background
# beside the UI tests on the cluster's nodes (mitcad#2886). CTEST_PHASE
# (above the build step) says "ended" once the ctest step has ended: this
# machine then takes UI tests too, beside the corpus as before.
ctest_corpus() {
  ctest_step
  echo ended > "$CTEST_PHASE"
  corpus_step here
}

# Each UI test within its time limit (ui_limit): UI_TIMEOUT, or the
# smaller limit of its own; a long test runs in parts, each a UI test with
# its own limit (mitcad#4802: each language, the command walk's parts, the
# .rvt import's corpus project apart).
run_ui_script() {
  timeout -k 30 "$(ui_limit "$1")" bash "tools/ui-$1-test.sh"
}

# ui_limit name: a UI test's time limit in seconds (mitcad#4802): the
# seconds of its header line "# check-all time limit: SECONDS" (from its
# known-good times, with the margin the line states) times the time scale,
# never above UI_TIMEOUT; UI_TIMEOUT without such a line. A Docked run's
# twin without a line of its own has its script's (ui_docked_base).
ui_limit() {
  local declared base
  declared=$(sed -n 's/^# check-all time limit: *\([0-9][0-9]*\).*/\1/p' "tools/ui-$1-test.sh" 2> /dev/null | head -n 1)
  base=$(ui_docked_base "$1")
  if [ -z "$declared" ] && [ -n "$base" ]; then
    declared=$(sed -n 's/^# check-all time limit: *\([0-9][0-9]*\).*/\1/p' "tools/ui-$base-test.sh" 2> /dev/null |
      head -n 1)
  fi
  if [ -n "$declared" ] && [ $((declared * TIME_SCALE)) -lt "$UI_TIMEOUT" ]; then
    echo $((declared * TIME_SCALE))
  else
    echo "$UI_TIMEOUT"
  fi
}

# walk_lookups: the command walk's translation lookups (mitcad#2755) from
# its parts (tools/ui-command-walk-<part>-test.sh, mitcad#4802), which
# under check-all only write their lists (check-logs/ui-command-walk-
# <part>.lookups.tsv, emptied at the UI step's start). When every part ran
# in this step and passed, their lists together refresh
# app/translations/lookups.tsv (tools/translations/check-lookups.py
# --refresh, as the walk in one piece did): a changed list leaves the
# refresh's lines in LOOKUPS_CHANGED, which the step names in its row. When
# only some ran or one failed, the list is not refreshed (a part's lookups
# alone would drop the others'), and the step says so.
walk_lookups() {
  local test part ran=() missing=() lists=() status merged=$LOGS/ui-command-walk.lookups.tsv
  local refresh=$LOGS/ui-command-walk.lookups-refresh.txt
  for test in tools/ui-command-walk-*-test.sh; do
    [ -f "$test" ] || continue
    part=${test#tools/ui-}
    part=${part%-test.sh}
    if [ -s "$LOGS/ui-$part.lookups.tsv" ] && [ "$(cut -d' ' -f1 "$LOGS/ui-$part.status" 2> /dev/null)" = 0 ]; then
      ran+=("$part")
      lists+=("$LOGS/ui-$part.lookups.tsv")
    else
      missing+=("$part")
    fi
  done
  [ ${#ran[@]} -gt 0 ] || return 0
  if [ ${#missing[@]} -gt 0 ]; then
    echo "== app/translations/lookups.tsv not refreshed: the command walk's parts ${missing[*]} did not" \
      "run or pass in this step (mitcad#4802)"
    return 0
  fi
  LC_ALL=C sort -u "${lists[@]}" > "$merged"
  python3 -I tools/translations/check-lookups.py app/translations --refresh "$merged" > "$refresh" 2>&1
  status=$?
  case $status in
    0) echo "== app/translations/lookups.tsv is the list of the command walk's lookups (${#ran[@]} parts)" ;;
    3) cp -f "$refresh" "$LOOKUPS_CHANGED" ;;
    *)
      echo "== the command walk's translation lookups could not be refreshed: $(tail -n 1 "$refresh")"
      record "translation-lookups list" 0 "FAIL(refresh)"
      ;;
  esac
}

# ui_counted name status: the exit status that a UI test's run counts with. A
# test that left itself out and still ended with 0 says so in its log
# ("skipped: ..." or "SKIP: ...", else "PASS: ... (skipped)" or "PASS: ... (not
# run here)") and counts as one that exits 77. As a pass its second or so stood
# in the check history as a run, and the first real run looked like a slowdown
# (mitcad#8083); the pass was also kept for its sources, so it did not run once
# its file was there. A test that leaves out a part says "skip the ...".
ui_counted() {
  if [ "$2" = 0 ] &&
    grep -qsE '^(skipped|SKIP): |^PASS: .*\((skipped|not run here)\)$' "$LOGS/ui-$1.log"; then
    echo 77
  else
    echo "$2"
  fi
}

# run_ui name: one UI test, with its exit status and time in <log>.status.
# The logs of a run that failed (the test's, and the application's that a
# failed test keeps, ui_keep_log) are kept as ui-<name>.failed.log and
# ui-<name>[.<instance>].failed.app.log when the test runs again (mitcad#102).
# Its CPU time (user and system, seconds; empty when not measured) goes to
# ui-<name>.cpu (mitcad#4803): on a node the runner's --on-node leaves it in
# <log>.usage, here bash's time gives it for the processes the test waited
# for. ui_run_line hands it to the runner, whose queue then books the test's
# measured cores on its host instead of one. How long the test waited for a
# processor on a node goes to ui-<name>.waited (W-540; empty when not known).
# Each run, the one on a node that was lost too, leaves its row in
# check-logs/ui-starts.tsv (ui_starts_row).
run_ui() {
  local start at status kept host=${UI_HOST[$1]:-local} cpu="" waited="" limit options script TIMEFORMAT='%3U %3S'
  if [ -f "$LOGS/ui-$1.status" ] && [ "$(cut -d' ' -f1 "$LOGS/ui-$1.status")" != 0 ]; then
    mv -f "$LOGS/ui-$1.log" "$LOGS/ui-$1.failed.log" 2> /dev/null
    for kept in "$LOGS/ui-$1".app.log "$LOGS/ui-$1".*.app.log; do
      case $kept in *.failed.app.log) continue ;; esac
      [ -f "$kept" ] && mv -f "$kept" "${kept%.app.log}.failed.app.log"
    done
    # Its pictures of the screen at the failure and its crashes' backtraces
    # (mitcad#5742), as ui-<name>.failed.fail-<line>.png and
    # ui-<name>.failed.crash-<n>.txt.
    for kept in "$LOGS/ui-$1".fail-*.png "$LOGS/ui-$1".crash-*.txt; do
      [ -f "$kept" ] && mv -f "$kept" "$LOGS/ui-$1.failed.${kept#"$LOGS/ui-$1".}"
    done
  fi
  start=$(now_us)
  at=$(epoch_now)
  if [ "$host" != local ]; then
    # On a cluster node (mitcad#2843), in this folder with this environment,
    # its output into the same log; 75: the node was lost, so the test runs
    # again here, once, and the node takes no more. The node's side keeps the
    # time limit: it alone knows how long the test waited for a processor
    # there, which does not count (W-540); an older runner has only the clock.
    limit=$(ui_limit "$1")
    options=(--on-node "$host" --log "$LOGS/ui-$1.log")
    script=(bash "tools/ui-$1-test.sh")
    if [ "$UI_NODE_LIMITS" = 1 ]; then
      options+=(--time-limit "$limit")
    else
      script=(timeout -k 30 "$limit" "${script[@]}")
    fi
    MITCAD_UI_LOG_DIR=$LOGS "$TESTRUN_BIN" "${options[@]}" -- "${script[@]}" 2> "$LOGS/ui-$1.node.log" 9>&-
    status=$(ui_counted "$1" $?)
    if [ "$status" != 75 ] && [ -s "$LOGS/ui-$1.log.usage" ]; then
      read -r cpu _ waited < "$LOGS/ui-$1.log.usage" || cpu="" waited=""
    fi
    ui_starts_row "$1" "$host" "$at" "$status"
    if [ "$status" = 75 ]; then
      echo "$host" >> "$LOGS/ui-nodes-lost.txt"
      echo "   ui-$1: its node ${UI_HOST_NAME[$host]:-$host} was lost (check-logs/ui-$1.node.log); again here"
      start=$(now_us)
      at=$(epoch_now)
      host=local
    fi
  fi
  if [ "$host" = local ]; then
    { time MITCAD_UI_LOG_DIR=$LOGS run_ui_script "$1" > "$LOGS/ui-$1.log" 2>&1 9>&-; } 2> "$LOGS/ui-$1.time"
    status=$(ui_counted "$1" $?)
    cpu=$(awk 'NF == 2 { printf "%.3f", $1 + $2 }' "$LOGS/ui-$1.time" 2> /dev/null)
    ui_starts_row "$1" local "$at" "$status"
  fi
  echo "$status $(seconds_since "$start")" > "$LOGS/ui-$1.status"
  echo "$cpu" > "$LOGS/ui-$1.cpu"
  echo "$waited" > "$LOGS/ui-$1.waited"
}

# epoch_now: the time now, epoch seconds with a decimal point in any locale.
epoch_now() { echo "${EPOCHREALTIME/[.,]/.}"; }
# ui_starts_row name host start status: a UI test's run that has ended, into
# check-logs/ui-starts.tsv (emptied at the UI step's start) for the check
# history's ui_runs: the test, which run of it in this step (1, 2, ...: one on
# a node that was lost, status 75, counts), its host (local or the node's
# address), its start and end (epoch seconds) and its exit status. Nothing in
# a check decides by it. Not a column of ui-runs.tsv: the test runner's
# --record-ui refuses a file with one more.
ui_starts_row() {
  local before
  before=$(cut -f1 "$LOGS/ui-starts.tsv" 2> /dev/null | grep -cxF "ui-$1")
  printf 'ui-%s\t%s\t%s\t%s\t%s\t%s\n' "$1" "$((before + 1))" "$2" "$3" "$(epoch_now)" "$4" \
    >> "$LOGS/ui-starts.tsv"
}
# ui_phase name: a phase of the UI step with its clock time, for the check
# history: ui-first (the first round starts), ui-round-done (it has ended),
# ui-again (the tests that failed among the others start again; not printed
# when none did) and ui-again-done. Only in the log: the phase file, by which
# the caller frees its build lock, has none of them.
ui_phase() { echo "== pipeline: phase $1 ($(date +%H:%M:%S))"; }

# The hosts the UI tests run on (mitcad#2843): "local" (this machine) and the
# cluster nodes that take work (mitcad-testrun --cluster-nodes, their
# addresses), each with its own UI tests at once (UI_ON) and its own rooms;
# UI_HOST: the host of each running test. A node that was lost during the
# step (its address in ui-nodes-lost.txt, written by run_ui) takes no more.
UI_HOSTS=(local)
declare -A UI_HOST_NAME=([local]=local)
declare -A UI_HOST
declare -A UI_ON
# ui_nodes: the cluster's nodes that take work now, once before the step
# (or before the ctest step, which they decide to run beside the UI tests,
# mitcad#2886); none without the runner or with the cluster's switch off.
UI_NODES_ASKED=0
ui_nodes() {
  local address name
  [ "$UI_NODES_ASKED" = 0 ] || return 0
  UI_NODES_ASKED=1
  : > "$LOGS/ui-nodes-lost.txt"
  [ "$TESTRUN" != off ] && [ -x "$TESTRUN_BIN" ] || return 0
  # Whether the runner keeps a UI test's time limit on the node (run_ui); a
  # pinned or stale one may be older.
  UI_NODE_LIMITS=0
  [[ $("$TESTRUN_BIN" --help 2> /dev/null) != *--time-limit* ]] || UI_NODE_LIMITS=1
  # The probe runs xdotool --version on each node (the UI tests need it).
  while IFS=$'\t' read -r address name; do
    [ -n "$address" ] || continue
    UI_HOSTS+=("$address")
    UI_HOST_NAME[$address]=${name:-$address}
  done < <("$TESTRUN_BIN" --cluster-nodes --ctest xdotool --out "$BUILD/testrun/ui-nodes" \
    2> "$LOGS/ui-nodes.log")
  if [ ${#UI_HOSTS[@]} -gt 1 ]; then
    local first="the nodes first, the least busy first, then this machine"
    ui_local_first && first="this machine first (MITCAD_CLUSTER_LOCAL_FIRST)"
    echo "== UI tests also on the cluster's nodes: ${UI_HOSTS[*]:1} (each $UI_JOBS at once; $first)"
  fi
}
# ui_local_first: whether MITCAD_CLUSTER_LOCAL_FIRST keeps the old order,
# this machine first (as the test runner's --local-first, mitcad#2870).
ui_local_first() {
  case ${MITCAD_CLUSTER_LOCAL_FIRST:-} in
    "" | 0 | [Nn][Oo] | [Oo][Ff][Ff] | [Ff][Aa][Ll][Ss][Ee]) return 1 ;;
    *) return 0 ;;
  esac
}
# ui_host_order: the hosts in the order a waiting test is offered to them
# (mitcad#2870): the nodes first, the one with the fewest UI tests running
# first (of equal counts the first listed), so that the UI tests spread
# evenly over the nodes, then this machine, which takes a test when no node
# does; with MITCAD_CLUSTER_LOCAL_FIRST this machine first and the nodes as
# listed (the old order).
ui_host_order() {
  local host
  if [ ${#UI_HOSTS[@]} -le 1 ] || ui_local_first; then
    printf '%s\n' "${UI_HOSTS[@]}"
    return
  fi
  for host in "${UI_HOSTS[@]:1}"; do
    printf '%s\t%s\n' "${UI_ON[$host]:-0}" "$host"
  done | sort -s -n -k1,1 | cut -f2
  echo local
}
# ui_reruns_on_nodes: whether the UI tests that failed among the others run
# again on the nodes, each alone on an idle node (mitcad#2870): with a node
# that has not been lost, unless MITCAD_CLUSTER_LOCAL_FIRST keeps the old
# order (UI_RETRY_JOBS at once on each host, this machine first).
ui_reruns_on_nodes() {
  local host
  ui_local_first && return 1
  # A rerun is sensitive to load and runs only on this machine (mitcad#2886,
  # ui_host_suits): bundle-dev-205's ui-orbit-screens failed on nodes in both
  # its runs. The rerun round then runs here, UI_RETRY_JOBS at once.
  step_order_local_only "" "$UI_JOBS" 1 && return 1
  for host in "${UI_HOSTS[@]:1}"; do
    ui_host_lost "$host" || return 0
  done
  return 1
}
# ui_host_lost host: whether a node was lost during the step.
ui_host_lost() {
  [ "$1" != local ] && grep -qxF "$1" "$LOGS/ui-nodes-lost.txt" 2> /dev/null
}
# UI_LOCAL_AFTER: with the UI tests beside the ctest step (mitcad#2886), the
# ctest step's phase file (CTEST_PHASE): this machine, which runs the ctest
# step's own share of the tests, takes UI tests only once that step has
# ended (or its group has ended without saying so), the nodes from the
# start; empty: this machine from the start, as before.
UI_LOCAL_AFTER=""
# UI_BESIDE_NODES: the nodes that take UI tests beside the ctest step
# (step_order_ui_nodes: half of them by default, MITCAD_UI_BESIDE_NODES),
# which the test runner's runs of that group leave out (--no-node); the
# other nodes take the runner's tests, and UI tests only once the group has
# ended, so that no node's processors are shared between the two
# (bundle-dev-205: geometry.port.0007, a test with a time limit, ran out of
# it beside a dozen UI tests on a node).
UI_BESIDE_NODES=()
# ui_host_open host: the host takes UI tests now.
ui_host_open() {
  local runs=0 node
  [ -n "$UI_LOCAL_AFTER" ] || return 0
  bg_runs ctest-corpus && runs=1
  if [ "$1" != local ]; then
    [ "$runs" = 0 ] && return 0
    for node in ${UI_BESIDE_NODES[@]+"${UI_BESIDE_NODES[@]}"}; do
      [ "$node" = "$1" ] && return 0
    done
    return 1
  fi
  step_order_local_open "$UI_LOCAL_AFTER" "$runs"
}
# ui_host_suits name host: the test may run on the host: anywhere, but a
# test sensitive to load (a learnt room below the cap, or running again
# after failing among the others) only here (step_order_local_only): its
# room was learnt here, and on a node it does not count the node's other
# work (bundle-dev-205: ui-orbit-screens failed on nodes twice). A room of 0
# in the first round goes to a node too (mitcad#2965): ui_admits starts it
# only where no other UI test runs and keeps every other one off while it
# runs, and the nodes come first (ui_host_order), so it runs alone on a node
# rather than among this machine's other work.
ui_host_suits() {
  [ "$2" = local ] && return 0
  ui_here_only "$1" && return 1
  [ "$UI_RETRYING" = 0 ] && [ "${UI_ROOM[$1]:-}" = 0 ] && return 0
  ! step_order_local_only "${UI_ROOM[$1]:-}" "$UI_JOBS" "$UI_RETRYING"
}
# UI_HERE_ONLY: the tests that run only on this machine, never on a cluster
# node, by their header line "# check-all here only: <why>" (mitcad#5171):
# what such a test needs is on this machine only (a graphics card's driver, a
# compositor), and on a node it would only skip.
declare -A UI_HERE_ONLY
# ui_here_read: fills UI_HERE_ONLY, once before the first round and with one
# grep for all the tests: a grep for each waiting test, at each of the
# queue's requests, took seconds with a thousand waiting.
ui_here_read() {
  local test
  UI_HERE_ONLY=()
  while IFS= read -r test; do
    test=${test#tools/ui-}
    UI_HERE_ONLY[${test%-test.sh}]=1
  done < <(grep -l '^# check-all here only:' tools/ui-*-test.sh 2> /dev/null)
}
# ui_here_only name: the test is in UI_HERE_ONLY.
ui_here_only() {
  [ -n "${UI_HERE_ONLY[$1]:-}" ]
}

# UI_ALONE: the tests that run with nothing beside them on their host, by
# their header line "# check-all alone: <why>" (W-141): what such a test
# measures (frame times, the time of an answer) other tests there change. A
# test's Docked twin ("# check-all docked pass of: <name>") has its mark.
declare -A UI_ALONE
# ui_alone_read: fills UI_ALONE, once and with one grep, as ui_here_read.
ui_alone_read() {
  local line test twin twins=()
  UI_ALONE=()
  while IFS= read -r line; do
    test=${line%%:*}
    test=${test#tools/ui-}
    test=${test%-test.sh}
    if [[ $line =~ docked\ pass\ of:\ *([A-Za-z0-9_-]+) ]]; then
      twins+=("$test ${BASH_REMATCH[1]}")
    else
      UI_ALONE[$test]=1
    fi
  done < <(grep -HE '^# check-all (alone|docked pass of):' tools/ui-*-test.sh 2> /dev/null)
  for twin in ${twins[@]+"${twins[@]}"}; do
    [ -z "${UI_ALONE[${twin#* }]:-}" ] || UI_ALONE[${twin%% *}]=1
  done
}
# ui_local_waker: ends when this machine opens for the UI tests, so that a
# UI round's wait (reap_ui's wait -n) wakes then even while no UI test ends.
ui_local_waker() {
  while ! ui_host_open local; do sleep 2; done
}

declare -A UI_PIDS
# Each UI test's fingerprint, kept with its passes.
declare -A UI_FINGERPRINTS
UI_RUNNING=0
# The UI tests that failed without crashing among the others, run again
# after them (mitcad#657): tests that count events in a wall-clock
# window (ui-drag-proxy, ui-pick, ui-render, ui-sweep) miss under load.
# They run UI_RETRY_JOBS at once (mitcad#2177), each with fewer other UI
# tests beside it than its failure had (UI_FIRST_BESIDE).
UI_AGAIN=()
declare -A UI_FIRST_BESIDE
UI_RETRYING=0
# The UI tests that crashed, run once more under gdb after the UI rounds
# (ui_gdb_reruns): the first test of each crash, at most UI_GDB_RERUNS.
UI_GDB_LATER=()
UI_GDB_RERUNS=${MITCAD_UI_GDB_RERUNS:-3}
# How many other UI tests ran beside each one (its most), handed to the test
# runner afterwards so that it learns each test's room (mitcad#790 step 5,
# mitcad#872): a test that fails beside others and passes alone lowers its
# own room, never the machine's UI cap (mitcad#2124).
declare -A UI_BESIDE
# ui_started name: the new test and every running one on its host count each
# other.
ui_started() {
  local other host=${UI_HOST[$1]:-local}
  local beside=$((${UI_ON[$host]:-0} - 1))
  UI_BESIDE[$1]=$beside
  for other in "${UI_PIDS[@]}"; do
    [ "${UI_HOST[$other]:-local}" = "$host" ] || continue
    [ "${UI_BESIDE[$other]:-0}" -ge "$beside" ] || UI_BESIDE[$other]=$beside
  done
}
# Each UI test's room, from the test runner's profiles (--ui-rooms,
# mitcad#872): the most other UI tests it may have beside it.
declare -A UI_ROOM
# ui_admits name [host]: on the host (default this machine), neither the test
# nor a running one would have more UI tests beside it than its room (the
# runner's concurrency::admits).
ui_admits() {
  local room other host=${2:-local}
  local on=${UI_ON[$host]:-0}
  room=${UI_ROOM[$1]:-}
  [ -z "$room" ] || [ "$on" -le "$room" ] || return 1
  for other in ${UI_PIDS[@]+"${UI_PIDS[@]}"}; do
    [ "${UI_HOST[$other]:-local}" = "$host" ] || continue
    room=${UI_ROOM[$other]:-}
    [ -z "$room" ] || [ "$on" -le "$room" ] || return 1
  done
  return 0
}
# ui_run_line name status seconds: one run for the test runner's --record-ui,
# with the host it ran on last (local: this machine, else the node's address;
# for the check history's per-test hosts, mitcad_private#353), its CPU
# time (run_ui's ui-<name>.cpu, empty when not measured; mitcad#4803) and, in
# a seventh column only where a node told it, how long it waited for a
# processor (ui-<name>.waited, W-540): an older runner refuses that column.
ui_run_line() {
  local cpu="" waited=""
  [ -s "$LOGS/ui-$1.cpu" ] && read -r cpu < "$LOGS/ui-$1.cpu"
  [ -s "$LOGS/ui-$1.waited" ] && read -r waited < "$LOGS/ui-$1.waited"
  printf 'ui-%s\t%s\t%s\t%s\t%s\t%s%s\n' "$1" "$2" "$3" "${UI_BESIDE[$1]:-0}" "${UI_HOST[$1]:-local}" \
    "$cpu" "${waited:+$'\t'$waited}" >> "$LOGS/ui-runs.tsv"
}
# reap_ui: waits for a background job to end, then records every UI test
# that has ended (ui_ended), not only the job the wait returned
# (mitcad#4569): `wait -n` collects one job a pass, and when that is the
# queue round's one-second sleep or another job of this script, the UI tests
# that had ended stayed counted as running and held the nodes' room.
reap_ui() {
  local pid=""
  wait -n -p pid
  [ -z "$pid" ] || ui_ended "$pid"
  step_order_reap_ended ui_ended "${!UI_PIDS[@]}"
}
# ui_failure_line name result status seconds [tsv]: a failed UI test's
# failure line and its crash reports' first frames, in the check's own
# output right below its FAIL or TIMEOUT line (mitcad#4881): its first
# "TestDriver: FAIL" or "FAIL" line, else why it stopped (its time limit, a
# crash, no window), never a graphics driver's notice at the app's end
# (tools/ui-failure-line.py says how it chooses). With a TSV file, its row
# there too (check-logs/ui-failures.tsv, a row per test that failed in the
# end), for the check history.
ui_failure_line() {
  local limit=""
  [ "$2" = TIMEOUT ] && limit=$(ui_limit "$1")
  python3 -I "$PIPE/tools/ui-failure-line.py" --logs "$LOGS" --name "$1" --result "$2" --status "$3" \
    --seconds "$4" ${limit:+--limit "$limit"} ${5:+--tsv "$5"} 2>&1 ||
    echo "   ui-$1 ($2): no failure line (tools/ui-failure-line.py failed)"
}

# ui_log_tail name: a failed UI test's last 40 lines below its failure line,
# without the slow steps it printed at its end (mitcad#5740: "slow step …",
# in check-logs/ui-slow-steps.tsv), which would push its failure out.
ui_log_tail() {
  grep -v '^slow step ' "$LOGS/ui-$1.log" | tail -n 40
}

# ui_goal_lines name: the stages a UI test measured against their goals
# ("goal: ...", tools/ui-dense-dxf-test.sh), below its result in the check's
# own output (mitcad#6489): of every run, a pass and a first run that failed
# before a second one passed. The next check in the slot overwrites the
# test's own log.
ui_goal_lines() {
  grep -s '^goal: ' "$LOGS/ui-$1.log" | head -n 20 | sed 's/^/      /'
  return 0
}

# ui_ended pid: records the UI test of the background job that has ended and
# been waited for (nothing for a job that is not a UI test, such as the
# queue round's sleep); a pass in a run that built is kept for the test's
# fingerprint. A failure among the others that is not a crash is not
# recorded yet: the test runs again after them with fewer beside it
# (UI_AGAIN), and its second result counts, "ok-again" for a pass.
ui_ended() {
  local pid=$1 name status seconds result=ok crashed=0 reason
  name=${UI_PIDS[$pid]:-}
  [ -n "$name" ] || return 0
  unset "UI_PIDS[$pid]"
  UI_RUNNING=$((UI_RUNNING - 1))
  UI_ON[${UI_HOST[$name]:-local}]=$((${UI_ON[${UI_HOST[$name]:-local}]:-1} - 1))
  read -r status seconds < "$LOGS/ui-$name.status"
  case $status in
    0) ;;
    # Exit 77, or 0 with a line that says so (ui_counted): the test could not
    # run here and says why (mitcad#5171: no compositor installed); a skip, not a pass, so that
    # it runs again next time.
    77) result=skipped ;;
    124 | 137) result=TIMEOUT ;;
    *) result=FAIL ;;
  esac
  if [ "$result" = FAIL ] && grep -qsE "crashed during|SIGSEGV|SIGABRT|terminate called|Segmentation fault" \
    "$LOGS/ui-$name.log" "$LOGS/ui-$name".*app.log "$LOGS/ui-$name".app.log; then
    crashed=1
  fi
  ui_run_line "$name" "$status" "$seconds"
  # A test stopped by its own limit (mitcad#4802) names the limit and the
  # part it was in (its log's last "---" line); on a node in the runner's
  # words, which tell the wait for a processor too (W-540).
  if [ "$result" = TIMEOUT ]; then
    reason=""
    [ "${UI_HOST[$name]:-local}" = local ] ||
      reason=$(sed -n 's/^mitcad-testrun --on-node .*: \(stopped at .*\)$/\1/p' "$LOGS/ui-$name.node.log" 2> /dev/null | tail -n 1)
    echo "   ui-$name: ${reason:-stopped at its time limit of $(ui_limit "$name") s}, in:" \
      "$(grep -E '^--- ' "$LOGS/ui-$name.log" 2> /dev/null | tail -n 1 | cut -c5-)"
  fi
  if [ "$result" = skipped ]; then
    # Its reason: its last "skipped: …" or "SKIP: …" line (the test library
    # prints the kept application log's path after it), else its last line.
    reason=$(grep -E '^(skipped|SKIP): ' "$LOGS/ui-$name.log" 2> /dev/null | tail -n 1)
    [ -n "$reason" ] || reason=$(grep -v '^slow step ' "$LOGS/ui-$name.log" 2> /dev/null | tail -n 1)
    echo "   skipped ui-$name ($seconds s): $reason"
    record "ui-$name" "$seconds" skipped
    return 0
  fi
  if [ "$result" != ok ] && [ "$crashed" = 0 ] && [ "$UI_RETRYING" = 0 ]; then
    echo "   $result ui-$name ($seconds s, ${UI_BESIDE[$name]:-0} beside it): again after the others," \
      "with fewer beside it"
    ui_failure_line "$name" "$result" "$status" "$seconds"
    ui_goal_lines "$name"
    ui_log_tail "$name"
    UI_AGAIN+=("$name")
    UI_FIRST_BESIDE[$name]=${UI_BESIDE[$name]:-0}
    return 0
  fi
  [ "$result" = ok ] && [ "$UI_RETRYING" = 1 ] && result=ok-again
  echo "   $result ui-$name ($seconds s)"
  if [ "$result" != ok ] && [ "$result" != ok-again ]; then
    ui_failure_line "$name" "$result" "$status" "$seconds" "$LOGS/ui-failures.tsv"
    ui_goal_lines "$name"
    ui_log_tail "$name"
  else
    ui_goal_lines "$name"
  fi
  record "ui-$name" "$seconds" "$result"
  # A crash (the app's crash handler logged its stack) runs the test once
  # more under gdb, for gdb's backtrace with lines; the test stays failed.
  # Not here but after the UI rounds (ui_gdb_reruns): in the round it held
  # the round, which starts no test while it runs.
  # Its gdb log says so until then: check-logs is not emptied between
  # checks, and an earlier check's backtrace must not stand beside this crash
  # (a check stopped before its UI step's end leaves this note).
  if [ "$crashed" = 1 ]; then
    UI_GDB_LATER+=("$name")
    echo "not run again under gdb yet: the UI step does so at its end (ui_gdb_reruns)" > "$LOGS/ui-$name.gdb.log"
  fi
  if [ "${result%-again}" = ok ] && [ "$BUILT" = 1 ] && [ "$UI_LAYOUT_FINGERPRINT" != unknown ]; then
    mkdir -p "$UI_PASSED"
    echo "${UI_FINGERPRINTS[$name]}" >> "$UI_PASSED/$name"
  fi
}

# ui_crash_signature name: the crashed UI test's crash, as its row in
# check-logs/ui-failures.tsv names it (ui_failure_line): its crash reports'
# first frames up to and including the first of MitCad's own (a program or
# library named mitcad…), at most five, without their addresses and folders,
# which differ from run to run; empty when the row names no frames. Up to
# MitCad's own frame, so that crashes through a common abort path (a Qt
# assertion, a thrown exception) at different places stay apart.
ui_crash_signature() {
  awk -F'\t' -v name="ui-$1" '$1 == name { frames = $5 } END { print frames }' "$LOGS/ui-failures.tsv" 2> /dev/null |
    sed -E 's/ \[0x[0-9a-fA-F]+\]//g; s#[^ |]*/##g' |
    awk -F' [|] ' '{
      key = ""
      for (i = 1; i <= NF && i <= 5; i++) {
        key = key (i > 1 ? " | " : "") $i
        if ($i ~ /^ *(lib)?mitcad/) break
      }
      print key
    }'
}

# ui_gdb_reruns: the UI tests that crashed (UI_GDB_LATER), once more under
# gdb here, after the UI rounds, for gdb's backtrace with lines, as
# ui-<name>.gdb.log; the tests stay failed whatever these runs give. Only the
# first test of each crash (ui_crash_signature) runs, at most UI_GDB_RERUNS
# (MITCAD_UI_GDB_RERUNS, default 3) in all, the tests whose crash reports
# name frames before those without; the others are named, a line for each
# crash, and their gdb logs say why they did not run (check-logs is not
# emptied between checks). In the round, one after another, a shutdown crash
# that every UI test hit held the round for each of them (bundle-dev-1195: 59
# reruns of one crash while the nodes idled). Every crashed test keeps its
# crash reports and the backtraces of every thread read from its core dump
# (mitcad#5742).
ui_gdb_reruns() {
  local name signature status ran=0 framed=() unsigned=() capped=() reran=()
  local -A sig=() first=() same=()
  [ ${#UI_GDB_LATER[@]} -gt 0 ] || return 0
  [[ $UI_GDB_RERUNS =~ ^[0-9]+$ ]] || UI_GDB_RERUNS=3
  echo "== UI tests that crashed, once more under gdb: the first of each crash, at most $UI_GDB_RERUNS" \
    "(MITCAD_UI_GDB_RERUNS)"
  for name in "${UI_GDB_LATER[@]}"; do
    sig[$name]=$(ui_crash_signature "$name")
    if [ -n "${sig[$name]}" ]; then
      framed+=("$name")
    else
      unsigned+=("$name")
    fi
  done
  for name in ${framed[@]+"${framed[@]}"} ${unsigned[@]+"${unsigned[@]}"}; do
    signature=${sig[$name]}
    if [ -n "$signature" ] && [ -n "${first["$signature"]:-}" ]; then
      same["$signature"]+=" ui-$name"
      echo "not run again under gdb: its crash report's first frames are those of" \
        "ui-${first["$signature"]}, which ran again under gdb in this check" > "$LOGS/ui-$name.gdb.log"
      continue
    fi
    if [ "$ran" -ge "$UI_GDB_RERUNS" ]; then
      capped+=("ui-$name")
      echo "not run again under gdb: $UI_GDB_RERUNS reruns under gdb ran in this check already" \
        "(MITCAD_UI_GDB_RERUNS)" > "$LOGS/ui-$name.gdb.log"
      continue
    fi
    if [ -n "$signature" ]; then
      first["$signature"]=$name
      reran+=("$name")
    fi
    ran=$((ran + 1))
    echo "   ui-$name crashed: once more under gdb (ui-$name.gdb.log)"
    mkdir -p "$LOGS/ui-$name.gdb"
    UI_GDB=1 MITCAD_UI_LOG_DIR=$LOGS/ui-$name.gdb run_ui_script "$name" \
      > "$LOGS/ui-$name.gdb.log" 2>&1 9>&-
    status=$?
    case $status in
      124 | 137)
        echo "the rerun under gdb was stopped at its time limit of $(ui_limit "$name") s (status $status)" \
          >> "$LOGS/ui-$name.gdb.log"
        ;;
    esac
  done
  for name in ${reran[@]+"${reran[@]}"}; do
    signature=${sig[$name]}
    [ -n "${same["$signature"]:-}" ] || continue
    echo "   not again under gdb, the same crash as ui-$name (its crash report's first frames):${same["$signature"]}"
  done
  if [ ${#capped[@]} -gt 0 ]; then
    echo "   not again under gdb, $UI_GDB_RERUNS reruns under gdb ran already: ${capped[*]}"
  fi
}

# ui_round cap name...: runs the UI tests in the order given, at most cap
# at once on each host (UI_HOSTS, this machine and the cluster's nodes,
# mitcad#2843, offered in the order of ui_host_order: the nodes first, the
# least busy first, mitcad#2870; without nodes only this machine): the first
# waiting test that a host's cap and rooms (ui_admits) admit starts there;
# while none does, the next to end makes room. Beside the ctest step only the
# open hosts take tests (ui_host_open), and a test sensitive to load runs
# only on this machine (ui_host_suits; mitcad#2886). Returns when all have
# ended. The round of the tests that failed among the others (UI_RETRYING=1)
# with nodes that take reruns (ui_reruns_on_nodes, mitcad#2870): each test
# alone on an idle node, as many at once as nodes are idle, and none on this
# machine while a node takes tests.
ui_round() {
  local cap=$1 picked i name host chosen order on_nodes=0
  shift
  local pending=("$@")
  while [ ${#pending[@]} -gt 0 ]; do
    picked=""
    chosen=""
    on_nodes=0
    [ "$UI_RETRYING" = 1 ] && ui_reruns_on_nodes && on_nodes=1
    mapfile -t order < <(ui_host_order)
    for host in "${order[@]}"; do
      if [ "$on_nodes" = 1 ]; then
        [ "$host" != local ] && [ "${UI_ON[$host]:-0}" = 0 ] || continue
      else
        [ "${UI_ON[$host]:-0}" -lt "$cap" ] || continue
      fi
      ui_host_lost "$host" && continue
      ui_host_open "$host" || continue
      for i in "${!pending[@]}"; do
        ui_host_suits "${pending[$i]}" "$host" || continue
        if ui_admits "${pending[$i]}" "$host"; then
          picked=$i
          chosen=$host
          break 2
        fi
      done
    done
    if [ -z "$picked" ]; then
      reap_ui
      continue
    fi
    name=${pending[$picked]}
    unset "pending[$picked]"
    pending=(${pending[@]+"${pending[@]}"})
    ui_start "$name" "$chosen"
  done
  while [ "$UI_RUNNING" -gt 0 ]; do reap_ui; done
}

# ui_start name host: starts the UI test on the host (local, or a node's
# address).
ui_start() {
  UI_HOST[$1]=$2
  UI_ON[$2]=$((${UI_ON[$2]:-0} + 1))
  run_ui "$1" < /dev/null &
  UI_PIDS[$!]=$1
  UI_RUNNING=$((UI_RUNNING + 1))
  ui_started "$1"
}

# ui_queue_state name...: the UI tests for the cluster's test queue
# (mitcad-testrun --queue-ui, mitcad#2906), a line each: those waiting
# (their last time, their room, 1 when only this machine takes them: a
# test that runs again after failing among the others, 1 when marked alone,
# UI_ALONE) and those running (their host, and the same mark). A test whose room is below the cap goes to a node too since
# mitcad#2953, when the node then holds at most its room of UI tests, itself
# counted (the queue's rule); a room of 0 first, to a node without UI tests,
# a node held for it while it waits, this machine only without a node
# (mitcad#2965). It is written at each of the queue's requests, with every
# waiting test: nothing here may start a process for a test.
ui_queue_state() {
  local name here again=0 pid
  step_order_local_only "" "$UI_JOBS" "$UI_RETRYING" && again=1
  for name in "$@"; do
    here=$again
    ui_here_only "$name" && here=1
    printf 'ready\t%s\t%s\t%s\t%s\t0\t%s\n' "$name" "${LAST[ui-$name]:-}" "${UI_ROOM[$name]:-}" "$here" \
      "${UI_ALONE[$name]:-0}"
  done
  for pid in "${!UI_PIDS[@]}"; do
    name=${UI_PIDS[$pid]}
    printf 'running\t%s\t%s\t%s\t0\t%s\n' "$name" "${UI_HOST[$name]:-local}" "${UI_ROOM[$name]:-}" \
      "${UI_ALONE[$name]:-0}"
  done
}

# ui_round_queue name...: the UI tests' first round through the cluster's
# test queue (mitcad#2906): every second, and whenever a test ends, the
# queue is asked with the tests waiting and running (ui_queue_state) and
# answers which start now and where, over every check's entries: the older
# check's first, MITCAD_UI_JOBS and the rooms on each host (on a node a
# test with a room below the cap only while the node then holds at most its
# room of UI tests), none on a node beside a timing-sensitive test. It also
# answers, for each running test, how many UI tests of every check run
# beside it on its host ("beside" lines, mitcad#2953): UI_BESIDE keeps the
# most, so that the rooms learn from the nodes and from the other checks'
# tests too. An answer that does not come starts nothing, and the queue is
# asked again (mitcad#7521: after one late answer the rest went on without
# it, and so shared the nodes with tests they did not count); when it has not
# answered for a minute (MITCAD_UI_QUEUE_WAIT, seconds), the rest go on by
# ui_round. Returns when all have ended.
ui_round_queue() {
  local pending=("$@") grants name host i hosts beside tick="" silent=""
  while [ ${#pending[@]} -gt 0 ] || [ "$UI_RUNNING" -gt 0 ]; do
    hosts=()
    for host in "${UI_HOSTS[@]:1}"; do
      ui_host_lost "$host" || hosts+=(--queue-host "$host")
    done
    ui_queue_state ${pending[@]+"${pending[@]}"} > "$LOGS/ui-queue.tsv"
    if grants=$("$TESTRUN_BIN" --queue-ui "$LOGS/ui-queue.tsv" --queue-pid $$ --ui-max "$UI_JOBS" \
      ${hosts[@]+"${hosts[@]}"} 2>> "$LOGS/ui-queue.log"); then
      silent=""
    else
      grants=""
      [ -n "$silent" ] || silent=$SECONDS
      if [ $((SECONDS - silent)) -ge "${MITCAD_UI_QUEUE_WAIT:-60}" ]; then
        echo "   the cluster's test queue did not answer (check-logs/ui-queue.log): the UI tests go on by this" \
          "script's own order"
        QUEUE=0
        ui_round "$UI_JOBS" ${pending[@]+"${pending[@]}"}
        return
      fi
    fi
    while IFS=$'\t' read -r name host beside; do
      [ -n "$name" ] && [ -n "$host" ] || continue
      # "beside NAME N": the UI tests beside a running one on its host.
      if [ "$name" = beside ] && [[ ${beside:-} =~ ^[0-9]+$ ]]; then
        [ "${UI_BESIDE[$host]:-0}" -ge "$beside" ] || UI_BESIDE[$host]=$beside
        continue
      fi
      for i in "${!pending[@]}"; do
        [ "${pending[$i]}" = "$name" ] || continue
        unset "pending[$i]"
        ui_start "$name" "$host"
        break
      done
    done <<< "$grants"
    pending=(${pending[@]+"${pending[@]}"})
    [ ${#pending[@]} -gt 0 ] || [ "$UI_RUNNING" -gt 0 ] || break
    # A test ends, or a second passes (the queue may have room then): one
    # sleep at a time, a new one once the last has ended.
    if [ -z "$tick" ] || ! kill -0 "$tick" 2> /dev/null; then
      sleep 1 9>&- &
      tick=$!
    fi
    reap_ui
  done
  "$TESTRUN_BIN" --queue-done --queue-pid $$ > /dev/null 2>> "$LOGS/ui-queue.log"
}

UI_TESTS=()
UI_SKIPPED=()
# The UI tests left out by their category, and those of another category run
# since their own files changed (mitcad#4909).
UI_CATEGORY_OUT=()
UI_CATEGORY_OWN=()
UI_BASE_FINGERPRINT=""
UI_COMMON_FINGERPRINT=""
UI_LAYOUT_FINGERPRINT=""
# The OCCT port's modelling patches and the CLI as the UI tests use it, once
# (mitcad#2136); UI_OCCT_MODELLING is read by the base's fingerprint too.
UI_OCCT_MODELLING=""
UI_OCCT_FINGERPRINT=""
UI_CLI_FINGERPRINT=""
# ui_plan: which UI tests run (UI_TESTS) and which are skipped, once: after
# the ctest step, or before it when the UI tests may run beside it
# (mitcad#2886).
UI_PLANNED=0
ui_plan() {
  local test name source sources=() own dropped=() one_pass=0 looped=0
  [ "$UI_PLANNED" = 0 ] || return 0
  UI_PLANNED=1
  # The dropped tests as the list says now: a dropped UI test is a skipped
  # row, a forced lead counts as named (ui_wanted, ui_named); the leads kept
  # for their result lines at the UI step's end.
  drop_decide ui
  UI_DROP_LEADS=(${DROP_FORCED_UI[@]+"${DROP_FORCED_UI[@]}"})
  for test in tools/ui-*-test.sh; do
    name=${test#tools/ui-}
    name=${name%-test.sh}
    # The macOS UI tests are ctests in the macOS VM (cmake/MacUiTests.cmake).
    case $name in macos*) continue ;; esac
    ui_wanted "$name" || continue
    if [ "${DROP_DECISION[ui-$name]:-}" = drop ]; then
      dropped+=("$name")
      record "ui-$name" 0 skipped
      continue
    fi
    # The paths a test declares must be there: a declaration left behind by a
    # move would leave the moved files to the common sources unnoticed.
    read -ra sources <<< "$(ui_declared "$name")"
    for source in ${sources[@]+"${sources[@]}"}; do
      if [ ! -e "$source" ]; then
        echo "ui-$name declares $source, which is not there"
        record "ui-$name sources" - "FAIL($source)"
      fi
    done
    # Its category (--categories, mitcad#4909) before the mode: left out
    # unless named in --only or its own files changed (then it runs).
    own=0
    if ! ui_named "$name" && ui_category_out "$name"; then
      if ui_own_changed "$name"; then
        own=1
        UI_CATEGORY_OWN+=("$name")
      else
        UI_CATEGORY_OUT+=("$name")
        record "ui-$name" 0 skipped
        continue
      fi
    fi
    if [ -z "$UI_BASE_FINGERPRINT" ]; then
      ui_test_deps
      UI_OCCT_MODELLING=$(ui_occt_modelling)
      UI_OCCT_FINGERPRINT=$(ui_occt_fingerprint)
      UI_CLI_FINGERPRINT=$(ui_cli_fingerprint)
      UI_BASE_FINGERPRINT=$(ui_base_fingerprint)
    fi
    if ui_smoke "$name" && [ -z "$UI_COMMON_FINGERPRINT" ]; then
      UI_COMMON_FINGERPRINT=$(files_digest "${UI_COMMON[@]}" | md5sum | cut -d' ' -f1)
    fi
    # The window's layout, once (an application start); without it no UI
    # test is skipped and no pass is kept.
    if [ -z "$UI_LAYOUT_FINGERPRINT" ]; then
      if UI_LAYOUT_FINGERPRINT=$(ui_layout_fingerprint); then
        echo "== $(cat "$LOGS/ui-layout.txt")"
      else
        UI_LAYOUT_FINGERPRINT=unknown
        echo "== window layout unknown (check-logs/ui-layout.log): no UI test is skipped"
      fi
    fi
    [ "$UI_ONE_PASS_ASKED" = 1 ] || ui_fingerprints_all
    if [ -n "${UI_ONE_PASS[$name]:-}" ]; then
      UI_FINGERPRINTS[$name]=${UI_ONE_PASS[$name]}
      one_pass=$((one_pass + 1))
    else
      UI_FINGERPRINTS[$name]=$(ui_fingerprint "$name" "$UI_BASE_FINGERPRINT" "$UI_COMMON_FINGERPRINT" \
        "$UI_LAYOUT_FINGERPRINT")
      looped=$((looped + 1))
    fi
    if [ "$UI" = auto ] && ! ui_named "$name" && [ "$own" = 0 ] && [ "$UI_LAYOUT_FINGERPRINT" != unknown ] &&
      grep -qxF "${UI_FINGERPRINTS[$name]}" "$UI_PASSED/$name" 2> /dev/null; then
      UI_SKIPPED+=("$name")
      record "ui-$name" 0 skipped
    else
      UI_TESTS+=("$name")
    fi
  done
  if [ "$UI_ONE_PASS_ASKED" = 1 ]; then
    echo "== ui: fingerprints: $one_pass from tools/ui-fingerprints.py $UI_ONE_PASS_SAID, $looped from the loop"
  fi
  if [ ${#UI_SKIPPED[@]} -gt 0 ]; then
    echo "== UI tests skipped, their sources are those of a run in which they passed: ${UI_SKIPPED[*]}"
  fi
  if [ ${#dropped[@]} -gt 0 ]; then
    echo "== UI tests dropped (test drop): ${dropped[*]}"
  fi
  if [ -n "$CATEGORIES" ]; then
    echo "== ui: categories: ${#UI_CATEGORY_OUT[@]} tests of another category left out," \
      "${#UI_CATEGORY_OWN[@]} run as their own files changed${UI_CATEGORY_OWN[*]:+: ${UI_CATEGORY_OWN[*]}}"
  fi
}

# ui_step: the UI tests UI_TESTS. Beside the ctest step (UI_LOCAL_AFTER set,
# mitcad#2886) the first round runs on the nodes and, once the ctest step
# has ended, here; the lint, the crates' test build, the ctest step and the
# corpus are joined after it, before ui-compute and the tests that run
# again, which run alone as before. The "ui (all)" row is the UI tests'
# time without that wait (its own row, "wait for ctest-corpus").
ui_step() {
  local rooms test room start waited=0 joined name first limit again=() lonely alone="" key
  if [ "$DRY" = 1 ]; then
    echo "== UI tests that would run: ${UI_TESTS[*]}"
    return 0
  fi
  if [ ${#UI_TESTS[@]} -eq 0 ]; then
    drop_lead_result ui "" ${UI_DROP_LEADS[@]+"${UI_DROP_LEADS[@]}"}
    return 0
  fi
  take_lock
  # The machine's UI cap from the test runner, unless --ui-jobs set the
  # number: the bound UI_JOBS itself (MITCAD_UI_JOBS, else 4), kept for the
  # memory budget only; contention failures lower only the tests' rooms
  # below, never this cap (mitcad#2124).
  rooms=""
  if [ "$UI_JOBS_GIVEN" = 0 ] && [ "$TESTRUN" != off ] && [ -x "$TESTRUN_BIN" ]; then
    UI_JOBS=$("$TESTRUN_BIN" --ui-cap --ui-max "$UI_JOBS" 2> /dev/null || echo "$UI_JOBS")
    # And each test's room, as the runner's scheduler keeps them
    # (mitcad#872): a test that failed beside others waits until few
    # enough run, instead of the machine's cap dropping for all of them.
    while IFS=$'\t' read -r test room; do
      if [[ $test == ui-* ]] && [[ $room =~ ^[0-9]+$ ]]; then
        UI_ROOM[${test#ui-}]=$room
        rooms+=" ${test#ui-} $room,"
      fi
    done < <("$TESTRUN_BIN" --ui-rooms 2> /dev/null)
  fi
  : > "$LOGS/ui-runs.tsv"
  : > "$LOGS/ui-starts.tsv"
  : > "$LOGS/ui-failures.tsv"
  : > "$LOOKUPS_CHANGED"
  # The command walk's parts write their lookups anew (walk_lookups).
  for test in tools/ui-command-walk-*-test.sh; do
    name=${test#tools/ui-}
    [ ! -f "$test" ] || : > "$LOGS/ui-${name%-test.sh}.lookups.tsv"
  done
  ui_nodes
  ui_here_read
  ui_alone_read
  echo "== UI tests, $UI_JOBS at once${rooms:+; rooms (the most other UI tests beside):${rooms%,}}"
  if [ -n "$UI_LOCAL_AFTER" ]; then
    echo "== UI tests beside the ctest step (mitcad#2886): on ${UI_BESIDE_NODES[*]} now (the test runner leaves" \
      "them out), here once the ctest step has ended, on the other nodes once it and the corpus have; the" \
      "tests sensitive to load only here"
    ui_local_waker 9>&- &
  fi
  if [ "$QUEUE" = 1 ]; then
    echo "== UI tests through the cluster's test queue beside the ctest and corpus steps (mitcad#2906): on" \
      "any host the queue gives, a test with a room below the cap on a node only within its room"
  fi
  # A test marked alone has a room of 0 whatever its runs taught, and the
  # queue keeps every other test off its host too (W-141).
  for name in "${UI_TESTS[@]}"; do
    [ -n "${UI_ALONE[$name]:-}" ] || continue
    UI_ROOM[$name]=0
    alone+=" ui-$name"
  done
  [ -z "$alone" ] || echo "== UI tests that run alone on their host (their header line \"# check-all alone:\"):$alone"
  # The tests with a room of 0 run first, each alone among the UI tests on
  # a node (mitcad#2965); without nodes here, where no other UI test runs.
  lonely=""
  for name in "${UI_TESTS[@]}"; do
    [ "${UI_ROOM[$name]:-}" = 0 ] && lonely+=" ui-$name"
  done
  if [ -n "$lonely" ] && [ ${#UI_HOSTS[@]} -gt 1 ]; then
    echo "== UI tests with a room of 0, first, each on a node with no other UI test (mitcad#2965):$lonely"
  fi
  start=$(now_us)
  # Longest first (unknown ones count as long); the compute tests at the end;
  # with nodes the tests with a room of 0 before all (mitcad#2965).
  mapfile -t PENDING < <(for name in "${UI_TESTS[@]}"; do
    [[ $name = compute || $name = compute-kernel ]] && continue
    key=${LAST[ui-$name]:-9999}
    [ -n "$lonely" ] && [ ${#UI_HOSTS[@]} -gt 1 ] && [ "${UI_ROOM[$name]:-}" = 0 ] && key=999999
    echo "$key $name"
  done | sort -rn | cut -d' ' -f2)
  ui_phase ui-first
  if [ "$QUEUE" = 1 ]; then
    ui_round_queue ${PENDING[@]+"${PENDING[@]}"}
  else
    ui_round "$UI_JOBS" ${PENDING[@]+"${PENDING[@]}"}
  fi
  ui_phase ui-round-done
  # Beside the ctest step (or through the queue): the groups started before
  # it end now, the wait left out of the UI tests' own time.
  if [ -n "$UI_LOCAL_AFTER" ] || [ "$STEPS_QUEUED" = 1 ]; then
    joined=$(now_us)
    bg_join cargo-tests
    bg_join lint
    bg_join ctest-corpus
    waited=$(($(now_us) - joined))
  fi
  # Alone means alone: the corpus group ends first.
  bg_join corpus
  for name in compute compute-kernel; do
    if [[ " ${UI_TESTS[*]} " == *" $name "* ]]; then
      echo "== ui-$name alone (mitcad#8)"
      ui_round 1 "$name"
    fi
  done
  if [ ${#UI_AGAIN[@]} -gt 0 ]; then
    # Again after the others, UI_RETRY_JOBS at once (mitcad#2177; 1 is the
    # earlier one at a time), each with fewer UI tests beside it than its
    # failure had (0 when that had none): its room for this round, so that
    # a pass still tells the test runner that the failure came from the
    # load (mitcad#657).
    for name in "${UI_AGAIN[@]}"; do
      first=${UI_FIRST_BESIDE[$name]:-0}
      limit=$((first > 0 ? first - 1 : 0))
      room=${UI_ROOM[$name]:-}
      if [ -z "$room" ] || [ "$room" -gt "$limit" ]; then
        UI_ROOM[$name]=$limit
      fi
    done
    mapfile -t again < <(for name in "${UI_AGAIN[@]}"; do
      echo "${LAST[ui-$name]:-9999} $name"
    done | sort -rn | cut -d' ' -f2)
    retry_at_once="$UI_RETRY_JOBS at once"
    ui_reruns_on_nodes && retry_at_once="each alone on an idle node (mitcad#2870)"
    echo "== UI tests failed among the others, again, $retry_at_once, each with fewer beside it:" \
      "${again[*]} (mitcad#657, mitcad#2177)"
    UI_RETRYING=1
    ui_phase ui-again
    ui_round "$UI_RETRY_JOBS" "${again[@]}"
    ui_phase ui-again-done
  fi
  ui_gdb_reruns
  # The lookup list the command walk wrote (mitcad#3036): the walk passed
  # with it, so that it does not run again only to find the list it wrote
  # unchanged; the row names the written list, to be committed with the
  # change, and passes as the walk's run again did before. The walk runs in
  # parts (mitcad#4802): the list is refreshed here from all of them.
  walk_lookups
  if [ -s "$LOOKUPS_CHANGED" ]; then
    echo "== app/translations/lookups.tsv written with the command walk's lookups: commit it with the change" \
      "($(grep -c '^new lookup: ' "$LOOKUPS_CHANGED") new; check-logs/${LOOKUPS_CHANGED##*/}; mitcad#2755)"
    head -n 20 "$LOOKUPS_CHANGED" | sed 's/^/   /'
    record "translation-lookups list" 0 written
  fi
  record "ui (all)" "$(seconds_since $((start + waited)))" -
  # The forced leads of the dropped tests: each one's last row, after the
  # tests that ran again.
  drop_lead_result ui "" ${UI_DROP_LEADS[@]+"${UI_DROP_LEADS[@]}"}
  if [ "$TESTRUN" != off ] && [ -x "$TESTRUN_BIN" ] && [ -s "$LOGS/ui-runs.tsv" ]; then
    "$TESTRUN_BIN" --record-ui "$LOGS/ui-runs.tsv" --ui-max "${MITCAD_UI_JOBS:-$UI_JOBS}" \
      > "$LOGS/ui-runs.log" 2>&1 || echo "   the test runner did not take the UI runs (check-logs/ui-runs.log)"
    ui_slow_steps_summary
  fi
}

# ui_slow_steps_summary: the UI tests' steps over 1 s (mitcad#5740), which
# the runner's --record-ui gathered from their logs into
# check-logs/ui-slow-steps.tsv (each test's own log has its lines, "slow
# step …"; the check history takes the table): how many, and the 10
# slowest.
ui_slow_steps_summary() {
  local table=$LOGS/ui-slow-steps.tsv rows tests
  [ -s "$table" ] || return 0
  rows=$(($(wc -l < "$table") - 1))
  [ "$rows" -gt 0 ] || return 0
  tests=$(tail -n +2 "$table" | cut -f1 | sort -u | wc -l)
  echo "== UI steps over 1 s: $rows in $tests tests (check-logs/ui-slow-steps.tsv), the slowest:"
  tail -n +2 "$table" | head -n 10 | awk -F '\t' '{ printf "   %6s s  %s  %s (%s): %s\n", $4, $1, $3, $2, substr($5, 1, 110) }'
}

# The steps' order (tools/check-step-order.sh, mitcad#2886). With the
# overlap, the ctest step to run, UI tests wanted and cluster nodes that
# take work, the UI tests are planned first, and when there are some to
# run the ctest step and then the corpus run in the background beside
# them. Otherwise, as before: the ctest step, the corpus in the background
# beside the UI tests (--overlap auto), the lint's group joined, the UI
# tests.
ui_any_wanted() { [ -z "$ONLY" ] || [[ ",$ONLY," == *",ui,"* ]] || [[ ",$ONLY," == *",ui-"* ]] || drop_ui_any; }
# Through the cluster's test queue (mitcad#2906, queue_up): the ctest step
# (in the background, ctest_queued; started beside the build step already
# when it could, ctest_beside_build, mitcad#2964), the corpus step (in the
# background) and the UI tests (ui_step's first round, ui_round_queue) run
# at once, and the queue places the entries of all three over every check
# that runs; no split of the nodes. ui-compute and the UI tests that run
# again keep their order, alone after the groups.
STEPS_QUEUED=0
if [ "$QUEUE" = 1 ] || { [ "$QUEUE_ASKED" = 0 ] && queue_up; }; then
  # The ctest step started beside the build step already (mitcad#2964).
  [ "$CTEST_BESIDE_BUILD" = 1 ] || ctest_queued_start
  corpus_step
  STEPS_QUEUED=1
  # The UI step's nodes and plan while the two groups start.
  ui_nodes
  ui_plan
elif overlapping && ctest_wanted && ui_any_wanted; then
  ui_nodes
  if [ ${#UI_HOSTS[@]} -gt 1 ]; then
    ui_plan
    if step_order_ui_beside 1 1 "${#UI_HOSTS[@]}" "${#UI_TESTS[@]}"; then
      # The nodes split between the UI tests and the runner's tests while
      # the group runs: the first ones (as many as step_order_ui_nodes
      # gives) take UI tests, the runner leaves them out.
      ui_beside_count=$(step_order_ui_nodes $((${#UI_HOSTS[@]} - 1)) "${MITCAD_UI_BESIDE_NODES:-}")
      UI_BESIDE_NODES=("${UI_HOSTS[@]:1:$ui_beside_count}")
      UI_LOCAL_AFTER=$CTEST_PHASE
      echo running > "$CTEST_PHASE"
      bg_start ctest-corpus ctest_corpus
    fi
  fi
fi
if [ -z "$UI_LOCAL_AFTER" ] && [ "$STEPS_QUEUED" = 0 ]; then
  ctest_step
  corpus_step
  # The crates' test build's group and lint's end before the UI tests:
  # their output and rows follow the ctest step's.
  bg_join cargo-tests
  bg_join lint
  ui_plan
fi
ui_step

# The groups when no UI test ran beside them.
bg_join cargo-tests
bg_join lint
bg_join ctest-corpus
bg_join corpus
cargo_where

# --- The fuzz targets of the file readers (mitcad#939, core/fuzz), with
# --full only: the synthetic seeds written, then each target for
# FUZZ_SECONDS ($MITCAD_FUZZ_SECONDS, else 60) on them, one after another.
# They need cargo-fuzz and a nightly toolchain; without them the step is
# skipped with a note. A finding fails the target's row
# (check-logs/fuzz:<target>.log); its input is in
# core/fuzz/artifacts/<target>/.
FUZZ_SECONDS=${MITCAD_FUZZ_SECONDS:-60}
fuzz_list() { (cd core && cargo +nightly fuzz list --fuzz-dir fuzz); }
fuzz_build() { (cd core && cargo +nightly fuzz build --fuzz-dir fuzz -O); }
# fuzz_run target: one target for FUZZ_SECONDS.
fuzz_run() {
  (cd core && cargo +nightly fuzz run --fuzz-dir fuzz -O "$1" -- \
    -max_total_time="$FUZZ_SECONDS" -timeout=20 -rss_limit_mb=2048)
}
if [ "$FULL" = 1 ] && wanted fuzz; then
  if [ "$DRY" = 1 ]; then
    echo "   would run every fuzz target of core/fuzz for $FUZZ_SECONDS s"
  elif ! cargo +nightly --version > /dev/null 2>&1 || ! cargo +nightly fuzz --version > /dev/null 2>&1; then
    echo "== fuzz: skipped: cargo-fuzz or the nightly toolchain is not installed" \
      "(docs/development.md, \"Fuzz targets of the file readers\")"
    record fuzz 0 skipped
  elif step fuzz-seeds cargo run -q --manifest-path core/fuzz/Cargo.toml --example write_seeds &&
    step fuzz-build fuzz_build; then
    mapfile -t FUZZ_TARGETS < <(fuzz_list 2> /dev/null)
    echo "== fuzz: ${#FUZZ_TARGETS[@]} targets, $FUZZ_SECONDS s each"
    if [ ${#FUZZ_TARGETS[@]} -eq 0 ]; then
      record "fuzz list" 0 FAIL
    fi
    for target in "${FUZZ_TARGETS[@]}"; do
      step "fuzz:$target" fuzz_run "$target"
    done
  fi
fi

record total "$(seconds_since "$RUN_START")" -
echo
column -t -s $'\t' "$TIMINGS" 2> /dev/null || cat "$TIMINGS"
if [ "$FAILED" = 0 ]; then
  echo "All checks passed."
else
  echo "FAILED: see the table and build/dev/check-logs/."
fi
exit "$FAILED"
