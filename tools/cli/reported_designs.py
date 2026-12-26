# SPDX-License-Identifier: MIT
"""Shared helpers of the cli tests on reporters' designs (mitcad#3748).

A reporter's design lies in a folder of its own under MITCAD_MITCAD_REPORTED
(never committed), as a `.mitcad` file or inside the report's `.zip` or
`.tar.gz`. A test
finds it by its content id (the first 8 hex digits of its SHA-256, or of the
archive that holds it) and copies it into the test's work folder, so that
nothing is written beside the reported files. A test whose design's id is
not known yet finds the one design in the folder whose features are those of
the report (`wanted`); a design there that is not the report's fails the
test rather than skipping it.

`run` runs mitcad-cli on a design with a script, optionally previewing a
command (`--preview`), asking a query or several of the same opening
(`--query`, mitcad#4858) and saving the result (`--save`). It and
`timed_run` print each run's time and the features that took a second or
more (`time <case>: <s> s`, from MITCAD_LOG_TIMING), so that a check's
log shows where a slow test's time goes (mitcad#4858); `timed_run` also
the steps of a kernel trace the caller turns on that took a second or more
(TRACED_STEPS, mitcad#4915; OWN_TIMES, mitcad#6054), and every traced step
that says why something was refused (TRACE_CAUSE, mitcad#5995).
"""

import hashlib
import json
import math
import os
import subprocess
import sys
import re
import tarfile
import threading
import time
import zipfile

# MITCAD_LOG_TIMING's line of a feature's evaluation (core/model
# recompute.rs): `Timing evaluate F7 Fillet2: 1234.56 ms`.
SLOW_FEATURE = re.compile(r"Timing evaluate (\S+ .*): ([0-9.]+) ms$")
SLOWEST = 5  # features printed per run
# The kernel traces whose steps a run times (timed_run, mitcad#4915): a
# line written and flushed as each step begins, which the caller turns on
# with its variable: the tapered extrusion's (MITCAD_TAPER_TRACE,
# `tapered` in geometry/src/sweep.cpp).
TRACED_STEPS = ("taper-trace: ",)
# The trace's own clock in a step's line (`taper-trace: 1.234 s: draft`).
TRACE_CLOCK = re.compile(r"^(\S+: )[0-9.]+ s: (.*)$")
# The lines of the kernel traces that give a step's time themselves
# (mitcad#6054): a try of a fillet or chamfer (MITCAD_DRESSUP_TRIES,
# `dressup-tries:   F3 fillet's way: as asked: returned in 0.427 s`) and a
# step of a shell (MITCAD_SHELL_TRACE, `shell trace: step the cavity:
# 14.694 s`, `… failed after 1.782 s`).
OWN_TIMES = re.compile(r"^((?:dressup-tries|shell trace): .*?)(?: in|: failed after|:) ([0-9.]+) s$")
# A timed step as it ends (MITCAD_STEP_TIMES or MITCAD_SHELL_TRACE), and a
# feature's evaluation as it starts and ends (evaluation_steps, mitcad#6822).
STEP_ENDED = re.compile(r"^shell trace: step (.*?)(: failed after|:) ([0-9.]+) s$")
EVALUATION = re.compile(r"^Timing evaluate (\S+) .*: (started|[0-9.]+ ms)$")
SLOW_STEP = 1.0  # seconds: a step printed from this long on
SLOWEST_STEPS = 8  # steps printed per run
# A traced step that says why something was refused, printed however long
# it took (print_trace_causes, mitcad#5995: the taper's resolved taper,
# `resolved taper (11 loops): rejected: the fuse, exact gave ...`; its
# taper from the profile's moving front, `front taper: not built: ...`), or
# where it is likely to be (`resolved taper (1 loop): crowded: 14 walls ...`).
TRACE_CAUSE = (": rejected: ", ": not built: ", ": crowded: ")
TRACE_CAUSES = 16  # such lines printed per run
TRACE_CAUSE_WIDTH = 400  # characters of each


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def check(condition, message):
    if not condition:
        fail(message)


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def _candidates(folder):
    """(name, bytes, ids) of every design in `folder`: its `.mitcad` files
    and the `.mitcad` files inside its `.zip` and `.tar.gz` archives; `ids` are the
    design's content id and, for one in an archive, the archive's."""
    found = []
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not os.path.isfile(path):
            continue
        lower = name.lower()
        if lower.endswith(".mitcad"):
            with open(path, "rb") as f:
                data = f.read()
            found.append((name, data, {content_id(data)}))
        elif lower.endswith(".zip"):
            with open(path, "rb") as f:
                archive = content_id(f.read())
            with zipfile.ZipFile(path) as z:
                for info in z.infolist():
                    # (A zip made on macOS also holds each file's resource
                    # fork, `__MACOSX/._<name>`: no design, mitcad#5467.)
                    if info.filename.startswith("__MACOSX/") or os.path.basename(info.filename).startswith("._"):
                        continue
                    if info.filename.lower().endswith(".mitcad"):
                        data = z.read(info)
                        found.append((f"{name}/{info.filename}", data, {content_id(data), archive}))
        elif lower.endswith(".tar.gz") or lower.endswith(".tgz"):
            # A report's tar archive (mitcad#4766): its designs read from it,
            # nothing unpacked.
            with open(path, "rb") as f:
                archive = content_id(f.read())
            with tarfile.open(path, "r:gz") as t:
                for member in t.getmembers():
                    if member.isfile() and member.name.lower().endswith(".mitcad"):
                        data = t.extractfile(member).read()
                        found.append((f"{name}/{member.name}", data, {content_id(data), archive}))
    return found


def find_design(work, folder_name, skip, ids=(), wanted=None):
    """The reporter's design copied into `work` as `reported.mitcad`, or None
    after the skip line `skip (...)` when the folder or the design is not
    there. `ids`: the content ids of the design or of its archive (any one
    finds it); without them, the one design whose loaded JSON `wanted`
    accepts."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, folder_name)
    if not reported or not os.path.isdir(folder):
        print(f"{skip} (MITCAD_MITCAD_REPORTED/{folder_name} is not there)")
        return None
    candidates = _candidates(folder)
    if ids:
        chosen = [c for c in candidates if c[2] & set(ids)]
        if not chosen:
            print(f"{skip} (no design {' or '.join(ids)} in {folder})")
            return None
        # One design, found in the folder and in an archive alike.
        name, data, _ = chosen[0]
    else:
        if not candidates:
            print(f"{skip} (no design in {folder})")
            return None
        matching = []
        for name, data, found_ids in candidates:
            try:
                design = json.loads(data.decode("utf-8"))
            except (UnicodeDecodeError, ValueError):
                continue
            if wanted(design):
                matching.append((name, data, found_ids))
        distinct = {content_id(data) for _, data, _ in matching}
        check(matching, f"no design in {folder} has the reported features "
                        f"({', '.join(c[0] for c in candidates)})")
        check(len(distinct) == 1, f"several designs in {folder} have the reported features: "
                                  f"{', '.join(c[0] for c in matching)}; name the test's by its id")
        name, data, _ = matching[0]
    os.makedirs(work, exist_ok=True)
    design = os.path.join(work, "reported.mitcad")
    with open(design, "wb") as out:
        out.write(data)
    print(f"the design {name} ({content_id(data)}) from {folder_name}/")
    return design


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def feature(design, name):
    """The feature named `name` in a loaded design, failing without it."""
    found = [f for f in design.get("features", []) if f.get("name") == name]
    check(len(found) == 1, f"the design has {len(found)} features named {name}, not 1")
    return found[0]


def value(design, v):
    """A definition's value as a number: a number, a parameter's name or
    an expression whose parameter the design stores with its value."""
    if isinstance(v, bool):
        fail(f"{v} is no number")
    if isinstance(v, (int, float)):
        return float(v)
    if isinstance(v, dict) and "value" in v:
        return value(design, v["value"])
    for p in design.get("parameters", []):
        if p.get("name") == v:
            return float(p["value"])
    fail(f"the design has no parameter {v!r}")
    return 0.0


def timed_run(case, arguments, **options):
    """subprocess.run of a mitcad-cli command with the model's feature
    times on (MITCAD_LOG_TIMING): prints `time <case>: <s> s` and the
    features that took a second or more (mitcad#4858: where a test's time
    goes is then in every check's log). Each line of standard error is
    timed as it comes, so that the steps of a kernel trace the caller
    turns on in `env` (TRACED_STEPS, written as each step begins) that took
    a second or more are printed too (print_slow_steps, mitcad#4915). The
    completed process, its stderr without the timing and trace lines, the
    whole of it in `timing` (evaluation_steps)."""
    env = dict(options.pop("env", None) or os.environ, MITCAD_LOG_TIMING="1")
    started = time.monotonic()
    process = subprocess.Popen(arguments, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                               encoding="utf-8", errors="replace", env=env, **options)
    lines = []  # (when it came, the line) of standard error

    def read_errors():
        for line in process.stderr:
            lines.append((time.monotonic(), line))

    reader = threading.Thread(target=read_errors, daemon=True)
    reader.start()
    stdout = process.stdout.read()
    process.wait()
    reader.join()
    ended = time.monotonic()
    stderr = "".join(line for _, line in lines)
    print_times(case, ended - started, stderr)
    print_slow_steps(lines, ended)
    print_trace_causes(lines)
    print_own_times(stderr)
    done = subprocess.CompletedProcess(arguments, process.returncode, stdout, untimed(stderr))
    done.timing = stderr
    return done


def print_trace_causes(lines):
    """The traced steps that say why a step was refused (TRACE_CAUSE), in
    their order, however long they took: the slow steps alone show where
    the time went, these why it was spent in vain (mitcad#5995). At most
    TRACE_CAUSES of them, each cut to TRACE_CAUSE_WIDTH characters."""
    causes = []
    for _, line in lines:
        if not line.startswith(TRACED_STEPS) or not any(cause in line for cause in TRACE_CAUSE):
            continue
        words = line.strip()
        m = TRACE_CLOCK.match(words)
        if m:
            words = f"{m.group(1)}{m.group(2)}"
        causes.append(words[:TRACE_CAUSE_WIDTH])
    for words in causes[:TRACE_CAUSES]:
        print(f"  cause {words}")
    if len(causes) > TRACE_CAUSES:
        print(f"  ... {len(causes) - TRACE_CAUSES} more refusals")


def print_slow_steps(lines, ended):
    """The traced steps (lines starting with one of TRACED_STEPS) that took
    a second or more: from the step's line to the next line of standard
    error, or to the end of the run for the last, the slowest first, at
    most SLOWEST_STEPS of them."""
    slow = []
    for k, (when, line) in enumerate(lines):
        if not line.startswith(TRACED_STEPS):
            continue
        until = lines[k + 1][0] if k + 1 < len(lines) else ended
        if until - when >= SLOW_STEP:
            # (The step's words without the trace's own clock, at most 160
            # characters: the taper's near cap lists every edge.)
            words = line.strip()
            m = TRACE_CLOCK.match(words)
            if m:
                words = f"{m.group(1)}{m.group(2)}"
            slow.append((until - when, words[:160], until == ended))
    slow.sort(reverse=True)
    for seconds, words, last in slow[:SLOWEST_STEPS]:
        print(f"  step {words}: {seconds:.1f} s{' (up to the end of the run)' if last else ''}")
    if len(slow) > SLOWEST_STEPS:
        print(f"  ... {len(slow) - SLOWEST_STEPS} more steps of a second or more")


def print_own_times(stderr):
    """The steps whose own line gives their time (OWN_TIMES) that took a
    second or more, in the order they ended, at most 3 * SLOWEST_STEPS of
    them (a try's line follows those of the tries inside it)."""
    slow = []
    for line in (stderr or "").splitlines():
        m = OWN_TIMES.match(line)
        if m and float(m.group(2)) >= SLOW_STEP:
            slow.append((m.group(1)[:200], float(m.group(2))))
    for words, seconds in slow[:3 * SLOWEST_STEPS]:
        print(f"  {words}: {seconds:.1f} s")
    if len(slow) > 3 * SLOWEST_STEPS:
        print(f"  ... {len(slow) - 3 * SLOWEST_STEPS} more steps of a second or more")


def print_times(case, seconds, stderr):
    """The run's time and its slowest features from the `Timing evaluate`
    lines of MITCAD_LOG_TIMING (each evaluation, a feature computed more
    than once in a run counted each time)."""
    print(f"time {case}: {seconds:.1f} s")
    slow = []
    for line in (stderr or "").splitlines():
        m = SLOW_FEATURE.match(line)
        if m and float(m.group(2)) >= 1000.0:
            slow.append((float(m.group(2)), m.group(1)))
    slow.sort(reverse=True)
    for ms, feature in slow[:SLOWEST]:
        print(f"  {feature}: {ms / 1000.0:.1f} s")
    if len(slow) > SLOWEST:
        print(f"  ... {len(slow) - SLOWEST} more of a second or more")


def evaluation_steps(timing, uid):
    """The evaluations of the feature `uid` that ran timed steps, in their
    order, from a run's `timing` (timed_run with MITCAD_STEP_TIMES in its
    `env`): (seconds, steps) each, the steps {name: [times run, seconds,
    times failed]} in the order they first ended. A step's time holds that
    of the steps inside it."""
    found = []
    steps = {}
    for line in (timing or "").splitlines():
        m = EVALUATION.match(line)
        if m:
            if m.group(2) != "started" and m.group(1) == uid and steps:
                found.append((float(m.group(2).split()[0]) / 1000.0, steps))
            steps = {}
            continue
        m = STEP_ENDED.match(line)
        if m:
            step = steps.setdefault(m.group(1), [0, 0.0, 0])
            step[0] += 1
            step[1] += float(m.group(3))
            step[2] += 1 if "failed" in m.group(2) else 0
    return found


def untimed(text):
    """The output without MITCAD_LOG_TIMING's lines and the traced steps'."""
    return "".join(line for line in (text or "").splitlines(keepends=True)
                   if not line.startswith(("Timing ",) + TRACED_STEPS))


def run(cli, work, case, design, steps, preview=None, query=None, save=None, store=None):
    """mitcad-cli run of the script `steps` on `design`; returns the
    preview's answer of `preview` (a command) and the answer of `query`,
    each None when not asked; with `save` the design is written there.
    `query` may be a list of queries, asked in turn of the same document
    (one opening of the design for them all, mitcad#4858): its answer is
    then the list of their answers. With `store` the opening takes the
    results that result store holds (`import-f3d --result-store`'s) instead
    of evaluating every feature again, as the application opens an import."""
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#3748: {case}."}] + steps, f, indent=1)
    arguments = [cli, "run", script, "--open", design]
    answers = {}
    asked_queries = query if isinstance(query, list) else [query] if query is not None else []
    for key, request in [("preview", preview)] + [(f"query{i or ''}", q) for i, q in enumerate(asked_queries)]:
        if request is None:
            continue
        asked = os.path.join(work, f"{case}-{key}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(request, f, indent=1)
        answers[key] = os.path.join(work, f"{case}-{key}-answer.json")
        arguments += [f"--{key.rstrip('0123456789')}", asked, answers[key]]
    if save is not None:
        arguments += ["--save", save]
    if store is not None:
        arguments += ["--result-store", store]
    done = timed_run(case, arguments)
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    preview_answer = load(answers["preview"]) if "preview" in answers else None
    query_answers = [load(answers[f"query{i or ''}"]) for i in range(len(asked_queries))]
    if isinstance(query, list):
        return [preview_answer, query_answers]
    return [preview_answer, query_answers[0] if query_answers else None]


def dist(a, b):
    return math.dist(a, b)


def along(arrow, length):
    """The point `length` along a size arrow from its origin."""
    return [arrow["origin"][i] + length * arrow["direction"][i] for i in range(3)]


def off_line(p, origin, direction):
    """The distance of `p` from the line through `origin` along the unit
    `direction`."""
    d = [p[i] - origin[i] for i in range(3)]
    t = sum(d[i] * direction[i] for i in range(3))
    return math.sqrt(max(0.0, sum(x * x for x in d) - t * t))


def turned(v, axis, angle):
    """`v` turned by `angle` about the unit `axis` (right-handed)."""
    c, s = math.cos(angle), math.sin(angle)
    k = axis
    cross = [k[1] * v[2] - k[2] * v[1], k[2] * v[0] - k[0] * v[2], k[0] * v[1] - k[1] * v[0]]
    dot = sum(k[i] * v[i] for i in range(3))
    return [v[i] * c + cross[i] * s + k[i] * dot * (1.0 - c) for i in range(3)]
