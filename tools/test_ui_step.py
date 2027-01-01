#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The UI step of the check script (docs/development.md, "The check script"),
run as the script has it: its functions are cut out of tools/check-all.sh by
name and run on a small tree of stand-in UI tests, with a stand-in test runner
for the cluster's nodes and its test queue. No application, no node and no
build is touched.

    python3 -I tools/test_ui_step.py        (the ctest repo.ui-step)

The scratch trees go to $UI_STEP_WORK (default build/ui-step-self-test in the
checkout), one per test, overwritten by each run and never removed.
"""

import json
import os
import re
import subprocess
import sys
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
CHECK = os.path.join(HERE, "check-all.sh")
STEP_ORDER = os.path.join(HERE, "check-step-order.sh")
WORK = os.path.abspath(os.environ.get("UI_STEP_WORK") or os.path.join(HERE, "..", "build", "ui-step-self-test"))

# In a check this test runs with what the check exports: its settings (the
# pending rows' MITCAD_TEST_CATEGORIES_FILE among them) are not the test's.
for _name in [n for n in os.environ if n.startswith("MITCAD_")]:
    del os.environ[_name]

# The script's functions the UI step is made of (`functions` adds what they call).
FUNCTIONS = (
    "now_us", "seconds_since", "record", "epoch_now", "ui_starts_row", "ui_phase", "run_ui_script", "ui_limit", "run_ui",
    "ui_nodes", "ui_local_first", "ui_host_order", "ui_reruns_on_nodes", "ui_host_lost", "ui_host_open",
    "ui_host_suits", "ui_here_read", "ui_started", "ui_admits", "ui_run_line", "reap_ui", "ui_ended", "ui_round", "ui_start",
    "ui_queue_state", "ui_round_queue", "ui_step",
)

# What the functions read of the script, and stand-ins for what they call
# besides: the groups in the background, the locks, the failure lines, the
# reruns under gdb and the summaries.
PRELUDE = r"""
set -uo pipefail
cd "$1" || exit 2
source "$STEP_ORDER"
BUILD=$1/build LOGS=$1/build/check-logs PIPE=$1
TIMINGS=$LOGS/timings.tsv HISTORY=$LOGS/history.tsv LOOKUPS_CHANGED=$LOGS/lookups-changed
STARTED=now FAILED=0 DRY=0 BUILT=0 TIME_SCALE=1 UI_TIMEOUT=30
TESTRUN=auto TESTRUN_BIN=$STUB_DIR/runner
UI_JOBS=12 UI_JOBS_GIVEN=0 UI_RETRY_JOBS=3
QUEUE=1 STEPS_QUEUED=1 UI_LOCAL_AFTER="" UI_BESIDE_NODES=()
UI_LAYOUT_FINGERPRINT=unknown UI_PASSED=$LOGS/passed
UI_HOSTS=(local) UI_NODES_ASKED=0
declare -A UI_HOST_NAME=([local]=local) UI_HOST UI_ON UI_PIDS UI_FINGERPRINTS UI_FIRST_BESIDE UI_BESIDE UI_ROOM LAST
declare -A UI_HERE_ONLY UI_ALONE
UI_RUNNING=0 UI_AGAIN=() UI_RETRYING=0 UI_GDB_LATER=() UI_DROP_LEADS=()
take_lock() { :; }
bg_runs() { return 1; }
bg_join() { echo "== joined $1"; }
drop_lead_result() { :; }
walk_lookups() { :; }
ui_slow_steps_summary() { :; }
ui_gdb_reruns() { echo "== gdb reruns: ${UI_GDB_LATER[*]:-none}"; }
ui_failure_line() { echo "ui-$1 ($2): the failure line"; }
ui_log_tail() { :; }
sleep() { command sleep 0.05; }
"""

# A stand-in UI test: the exit status of its next run from plan/<name> (a
# line a run, 0 after the last), and a line for each run in ran/<name>; with a
# file goals-<name>, the run's goal line, with a file says-<name>, its text.
UI_TEST = """#!/usr/bin/env bash
n=$(grep -c . "$STUB_DIR/ran/{name}")
echo run >> "$STUB_DIR/ran/{name}"
[ ! -s "$STUB_DIR/goals-{name}" ] || echo "goal: run $((n + 1)) $(cat "$STUB_DIR/goals-{name}")"
[ ! -s "$STUB_DIR/says-{name}" ] || cat "$STUB_DIR/says-{name}"
command sleep 0.1
exit "$(sed -n "$((n + 1))p" "$STUB_DIR/plan/{name}" | grep . || echo 0)"
"""

# The stand-in runner. Its queue starts a test only this machine takes here, a
# test with a room of 0 on a node with no other UI test, any other on the node
# with the fewest; without a node it starts them here.
RUNNER = """#!{python} -I
import json, os, subprocess, sys
stub = os.environ["STUB_DIR"]
args = sys.argv[1:]


def lines(name):
    try:
        with open(os.path.join(stub, name), encoding="utf-8") as f:
            return [x for x in f.read().splitlines() if x]
    except OSError:
        return []


if args[0] == "--ui-cap":
    print(12)
elif args[0] == "--ui-rooms":
    print("\\n".join(lines("rooms")))
elif args[0] == "--cluster-nodes":
    print("\\n".join(lines("nodes")))
elif args[0] == "--help":
    print("\\n".join(lines("help")))
elif args[0] == "--on-node":
    address, log, command = args[1], args[3], args[args.index("--") + 1:]
    if address in lines("lost"):
        sys.exit(75)
    with open(os.path.join(stub, "on-node"), "a", encoding="utf-8") as f:
        f.write(json.dumps(args[4:]) + "\\n")
    if lines("usage"):
        with open(log + ".usage", "w", encoding="utf-8") as f:
            f.write(lines("usage")[0] + "\\n")
    with open(log, "wb") as f:
        sys.exit(subprocess.run(command, stdout=f, stderr=f).returncode)
elif args[0] == "--queue-ui":
    with open(args[1], encoding="utf-8") as f:
        rows = [x.split("\\t") for x in f.read().splitlines()]
    ready = [r[1:] for r in rows if r[0] == "ready"]
    running = [r[1:] for r in rows if r[0] == "running"]
    hosts = [args[i + 1] for i, a in enumerate(args) if a == "--queue-host"]
    with open(os.path.join(stub, "asks"), "a", encoding="utf-8") as f:
        f.write(json.dumps(dict(ready=ready, running=running, hosts=hosts)) + "\\n")
    # The asks (from 1) that get no answer, or "all".
    if "all" in lines("silent") or str(len(lines("asks"))) in lines("silent"):
        sys.exit(3)
    on = dict((h, sum(1 for r in running if r[1] == h)) for h in hosts)
    for name, _, room, here, *_ in ready:
        free = sorted((n, h) for h, n in on.items() if room != "0" or n == 0)
        if here == "1" or not hosts or name in lines("only-here"):
            print(name + "\\tlocal")
        elif free:
            on[free[0][1]] += 1
            print(name + "\\t" + free[0][1])
"""


def functions(text, names):
    """The named functions of the check script, as it has them, and the ui_*
    functions they call that PRELUDE has no stand-in for."""
    out = []
    todo, seen = list(names), set(names) | set(re.findall(r"^(\w+)\(\)", PRELUDE, re.M))
    for name in todo:
        m = re.search(r"^%s\(\) \{(?:.*\}$|.*\n(?:.*\n)*?\}$)" % re.escape(name), text, re.M)
        if not m:
            raise AssertionError("the check script has no function " + name)
        out.append(m.group(0))
        for called in re.findall(r"\bui_[a-z_]+\b", m.group(0)):
            if called not in seen and re.search(r"^%s\(\) \{" % called, text, re.M):
                seen.add(called)
                todo.append(called)
    return "\n".join(out) + "\n"


def bash_is_new_enough():
    """`wait -n -p`, the check script's own need, is in bash 5.1."""
    try:
        return subprocess.run(["bash", "-c", "((BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] >= 501))"],
                              capture_output=True).returncode == 0
    except OSError:
        return False


@unittest.skipIf(os.name == "nt", "the check script runs off Windows")
@unittest.skipUnless(bash_is_new_enough(), "the check script needs bash 5.1")
class UiStep(unittest.TestCase):
    NODES = "10.0.0.7\tnode-7\n10.0.0.8\tnode-8\n10.0.0.9\tnode-9\n"

    def setUp(self):
        self.root = os.path.join(WORK, self.id().rsplit(".", 1)[-1])
        self.stub = os.path.join(self.root, "stub")
        self.logs = os.path.join(self.root, "build", "check-logs")
        # An earlier run's files are emptied, not removed.
        for folder, _, files in os.walk(self.root):
            for name in files:
                with open(os.path.join(folder, name), "w", encoding="utf-8"):
                    pass
        for folder in ("tools", "stub/plan", "stub/ran", "build/check-logs"):
            os.makedirs(os.path.join(self.root, folder), exist_ok=True)
        self.write("stub/runner", RUNNER.replace("{python}", sys.executable))
        os.chmod(os.path.join(self.stub, "runner"), 0o755)

    def write(self, name, text):
        with open(os.path.join(self.root, name), "w", encoding="utf-8") as f:
            f.write(text)

    def read(self, name):
        with open(os.path.join(self.root, name), encoding="utf-8") as f:
            return f.read()

    def step(self, plan, nodes=NODES, body="ui_step\n", env=None, marked=(), headers=None, **stub):
        """Runs the UI step on the tests of `plan` (name: its runs' exit
        statuses), those in `marked` with the mark of a test for this machine
        only, those in `headers` with that header, and returns its output's lines."""
        for name, statuses in plan.items():
            mark = "# check-all here only: a stand-in's reason\n" if name in marked else (headers or {}).get(name, "")
            self.write("tools/ui-%s-test.sh" % name, UI_TEST.replace("{name}", name).replace("\n", "\n" + mark, 1))
            self.write("stub/plan/" + name, "".join("%d\n" % s for s in statuses))
            self.write("stub/ran/" + name, "")
        self.write("stub/nodes", nodes)
        for name, text in stub.items():
            self.write("stub/" + name.replace("_", "-"), text)
        with open(CHECK, encoding="utf-8") as f:
            text = f.read()
        script = PRELUDE + functions(text, FUNCTIONS) + "UI_TESTS=(%s)\n" % " ".join(plan) + body
        self.write("step.sh", script)
        done = subprocess.run(["bash", os.path.join(self.root, "step.sh"), self.root], capture_output=True, text=True,
                              timeout=60, env=dict(os.environ, STUB_DIR=self.stub, STEP_ORDER=STEP_ORDER, **(env or {})))
        self.assertEqual(done.stderr, "")
        return done.stdout.splitlines()

    def starts(self):
        """check-logs/ui-starts.tsv: [(name, attempt, host, start, end, status)]."""
        rows = [x.split("\t") for x in self.read("build/check-logs/ui-starts.tsv").splitlines()]
        return [(n, int(a), h, float(s), float(e), int(st)) for n, a, h, s, e, st in rows]

    def phases(self, out):
        return [m.group(1) for m in (re.match(r"== pipeline: phase ([a-z-]+) \(\d\d:\d\d:\d\d\)$", x) for x in out) if m]

    def results(self):
        return dict(x.split("\t")[::2] for x in self.read("build/check-logs/timings.tsv").splitlines())

    def test_each_run_has_its_start_host_and_status(self):
        before = time.time()
        out = self.step({"pick": [0], "sweep": [1, 0], "compute": [0]})
        after = time.time()
        rows = self.starts()
        self.assertEqual(sorted((n, a, st) for n, a, _, _, _, st in rows),
                         [("ui-compute", 1, 0), ("ui-pick", 1, 0), ("ui-sweep", 1, 1), ("ui-sweep", 2, 0)])
        for _, _, _, start, end, _ in rows:
            self.assertTrue(before - 1 <= start < end <= after + 1, (before, start, end, after))
        by = {(n, a): (h, s, e) for n, a, h, s, e, _ in rows}
        self.assertRegex(by[("ui-pick", 1)][0], r"^10\.0\.0\.\d$")
        self.assertGreaterEqual(by[("ui-sweep", 2)][1], by[("ui-sweep", 1)][2])
        self.assertEqual(self.phases(out), ["ui-first", "ui-round-done", "ui-again", "ui-again-done"])
        self.assertEqual(self.results()["ui-sweep"], "ok-again")
        # The runner's own table keeps its six columns, which it checks.
        self.assertEqual({len(x.split("\t")) for x in self.read("build/check-logs/ui-runs.tsv").splitlines()}, {6})

    def test_a_lost_node_has_a_row_of_its_own(self):
        self.step({"pick": [0]}, nodes="10.0.0.7\tnode-7\n", lost="10.0.0.7\n")
        self.assertEqual([(n, a, h, st) for n, a, h, _, _, st in self.starts()],
                         [("ui-pick", 1, "10.0.0.7", 75), ("ui-pick", 2, "local", 0)])

    def test_a_nodes_time_limit_and_wait(self):
        # W-540: the node's side keeps the limit, and what the test waited for
        # a processor there goes to the test runner; an older runner does neither.
        usage = "1.500 4096 2.500\n"
        node = "10.0.0.7\tnode-7\n"
        header = {"pick": "# check-all time limit: 20\n"}
        for help_text, options, command, row in (
                ("--time-limit SECS\n", ["--time-limit", "20"], ["bash"], ["1.500", "2.500"]),
                ("--on-node ADDRESS\n", [], ["timeout", "-k", "30", "20", "bash"], ["1.500"])):
            with self.subTest(help_text=help_text):
                self.write("stub/on-node", "")
                self.step({"pick": [0]}, nodes=node, headers=header, help=help_text,
                          usage=usage if options else "1.500 4096\n")
                asked = json.loads(self.read("stub/on-node"))
                self.assertEqual(asked, options + ["--"] + command + ["tools/ui-pick-test.sh"])
                rows = [x.split("\t") for x in self.read("build/check-logs/ui-runs.tsv").splitlines()]
                self.assertEqual([r[4:] for r in rows], [["10.0.0.7"] + row])
        # Lost there and run here: nothing of a node's wait.
        self.step({"pick": [0]}, nodes=node, headers=header, help="--time-limit SECS\n", usage=usage, lost="10.0.0.7\n")
        self.assertEqual({len(x.split("\t")) for x in self.read("build/check-logs/ui-runs.tsv").splitlines()}, {6})

    def test_a_round_without_failures_or_nodes(self):
        out = self.step({"pick": [0], "sweep": [0]}, nodes="",
                        body="QUEUE=0 STEPS_QUEUED=0\necho 'ui-old 1 local 1 2 0' > \"$LOGS/ui-starts.tsv\"\nui_step\n")
        self.assertEqual(self.phases(out), ["ui-first", "ui-round-done"])
        # The table of the step before is emptied.
        self.assertEqual(sorted((n, a, h, st) for n, a, h, _, _, st in self.starts()),
                         [("ui-pick", 1, "local", 0), ("ui-sweep", 1, "local", 0)])

    def test_the_goal_lines_of_every_run_are_in_the_output(self):
        # mitcad#6489: the first run missed a goal and the second passed; the
        # test's own log holds the second's lines only.
        out = self.step({"dense": [1, 0], "pick": [0], "sweep": [0]}, goals_dense="of the scene\n",
                        goals_pick="of a pick\n")
        self.assertEqual(sorted(x for x in out if "goal: " in x),
                         ["      goal: run 1 of a pick", "      goal: run 1 of the scene",
                          "      goal: run 2 of the scene"])
        failed = next(i for i, x in enumerate(out) if x.startswith("   FAIL ui-dense ("))
        self.assertEqual(out[failed + 1:failed + 3],
                         ["ui-dense (FAIL): the failure line", "      goal: run 1 of the scene"])
        self.assertNotIn("run 1", self.read("build/check-logs/ui-dense.log"))

    def test_a_test_that_left_itself_out_is_no_pass(self):
        # mitcad#8083: 1 s without its private file stood in the history as a
        # run, and the first real one as a slowdown. A part left out is a run.
        said = {"reported": "PASS: the reported design (skipped)", "wayland": "PASS: on Wayland (not run here)",
                "screens": "skipped: xrandr missing", "live": "SKIP: no broker",
                "part": "skip the reported design\nPASS: the rest, 2 items (1 skipped), as before"}
        out = self.step({name: [0] for name in said},
                        body="BUILT=1 UI_LAYOUT_FINGERPRINT=known\nmkdir -p \"$UI_PASSED\"\n"
                             "for t in \"${UI_TESTS[@]}\"; do UI_FINGERPRINTS[$t]=sources; : > \"$UI_PASSED/$t\"; done\n"
                             "ui_step\n",
                        **{"says_" + name: text + "\n" for name, text in said.items()})
        left_out = {"ui-" + name: name != "part" for name in said}
        self.assertEqual({n: r for n, r in self.results().items() if n in left_out},
                         {n: "skipped" if left else "ok" for n, left in left_out.items()})
        # What the history's ui_runs and the test runner's profile are made of.
        status = {n: 77 if left else 0 for n, left in left_out.items()}
        self.assertEqual({n: st for n, *_, st in self.starts()}, status)
        self.assertEqual({x.split("\t")[0]: int(x.split("\t")[1])
                          for x in self.read("build/check-logs/ui-runs.tsv").splitlines()}, status)
        # No pass is kept for its sources, so it runs once its file is there.
        self.assertEqual({n: self.read("build/check-logs/passed/" + n[3:]) for n in left_out},
                         {n: "" if left else "sources\n" for n, left in left_out.items()})
        self.assertTrue([x for x in out if x.startswith("   skipped ui-reported (")
                         and x.endswith("PASS: the reported design (skipped)")], out)

    def test_one_answer_that_does_not_come_leaves_the_queue_in_charge(self):
        # mitcad#7521: after one late answer the UI tests went on by the
        # script's own order and shared the nodes with tests they did not count.
        own_order = "script's own order"
        out = self.step({"pick": [0], "sweep": [0]}, silent="1\n")
        self.assertFalse([x for x in out if own_order in x], out)
        self.assertGreater(len(self.read("stub/asks").splitlines()), 1)
        self.assertEqual({h for _, _, h, _, _, _ in self.starts()} & {"local"}, set())
        # A queue that stays silent is given up after the wait.
        out = self.step({"pick": [0], "sweep": [0]}, nodes="", silent="all\n",
                        env={"MITCAD_UI_QUEUE_WAIT": "0"})
        self.assertEqual(len([x for x in out if own_order in x]), 1, out)
        self.assertEqual({st for *_, st in self.starts()}, {0})

    def test_a_test_with_the_mark_runs_only_on_this_machine(self):
        # By the queue's order and by the script's own; the marks are read once,
        # with one grep.
        counted = ('grep() { [[ $* != *"check-all here only"* ]] || echo read >> "$STUB_DIR/mark-reads"\n'
                   '  command grep "$@"; }\n')
        for order in ("", "QUEUE=0\n"):
            with self.subTest(order=order):
                self.write("stub/mark-reads", "")
                self.step({"gpu": [1, 0], "pick": [0], "sweep": [0]}, body=counted + order + "ui_step\n",
                          marked=("gpu",))
                hosts = {(n, a): h for n, a, h, _, _, _ in self.starts()}
                self.assertEqual((hosts[("ui-gpu", 1)], hosts[("ui-gpu", 2)]), ("local", "local"))
                self.assertNotIn("local", (hosts[("ui-pick", 1)], hosts[("ui-sweep", 1)]))
                self.assertEqual(self.read("stub/mark-reads"), "read\n")

    def test_a_test_marked_alone_goes_to_the_queue_as_one(self):
        # W-141: the mark holds over a learnt room, and for the Docked twin.
        out = self.step({"speed": [0], "speed-docked": [0], "pick": [0]}, rooms="ui-speed\t3\nui-pick\t4\n",
                        headers={"speed": "# check-all alone: a stand-in's reason\n",
                                 "speed-docked": "# check-all docked pass of: speed\n"})
        asks = [json.loads(x) for x in self.read("stub/asks").splitlines()]
        self.assertEqual({r[0]: (r[2], r[5]) for r in asks[0]["ready"]},
                         {"speed": ("0", "1"), "speed-docked": ("0", "1"), "pick": ("4", "0")})
        # Which of them a later ask still finds running is the machine's.
        self.assertLessEqual({(r[0], r[2], r[4]) for ask in asks for r in ask["running"]},
                             {("speed", "0", "1"), ("speed-docked", "0", "1"), ("pick", "4", "0")})
        self.assertEqual([x for x in out if x.startswith("== UI tests that run alone")],
                         ["== UI tests that run alone on their host (their header line \"# check-all alone:\"):"
                          " ui-speed ui-speed-docked"])

    def test_the_queue_state_of_2000_waiting_tests_starts_no_process(self):
        # With a grep for each waiting test the queue was asked every 5 to 6 s
        # instead of every second, and the machines stood nearly empty.
        # A command outside the shell is not found and noted; a subshell is
        # noted by its first command.
        out = self.step({"gpu": [0]}, marked=("gpu",), body=r"""
names=(gpu)
for ((i = 1; i < 2000; i++)); do names+=("made-up-$i"); done
UI_PIDS[1]=pick
UI_HOST[pick]=10.0.0.7
LAST[ui-made-up-1]=7
UI_ROOM[made-up-1]=3
ui_here_read
start=$(now_us)
for ((i = 0; i < 200; i++)); do command sleep 0; done
control=$(($(now_us) - start))
start=$(now_us)
ui_queue_state "${names[@]}" > "$LOGS/state.tsv"
took=$(($(now_us) - start))
[ "$took" -lt "$control" ] || echo "slow: $took us, 200 processes $control us"
: > "$LOGS/processes"
command_not_found_handle() { echo "$1" >> "$LOGS/processes"; return 127; }
set -T
PATH=/nonexistent
trap '[ "$BASHPID" = "$$" ] || echo "$BASH_COMMAND" >> "$LOGS/processes"' DEBUG
ui_queue_state "${names[@]}" > "$LOGS/state-counted.tsv"
trap - DEBUG
""")
        self.assertEqual(out, [])
        self.assertEqual(self.read("build/check-logs/processes").splitlines()[:5], [])
        state = self.read("build/check-logs/state.tsv").splitlines()
        self.assertEqual(self.read("build/check-logs/state-counted.tsv").splitlines(), state)
        self.assertEqual(state[:3], ["ready\tgpu\t\t\t1\t0\t0", "ready\tmade-up-1\t7\t3\t0\t0\t0",
                                     "ready\tmade-up-2\t\t\t0\t0\t0"])
        self.assertEqual((len(state), state[-1]), (2001, "running\tpick\t10.0.0.7\t\t0\t0"))

    def test_the_phases_stay_out_of_the_phase_file(self):
        with open(CHECK, encoding="utf-8") as f:
            text = f.read()
        self.assertNotIn("PIPELINE_PHASE", functions(text, ["ui_phase"]))
        self.assertNotRegex(text, r"pipeline_mark ui-")


if __name__ == "__main__":
    unittest.main()
