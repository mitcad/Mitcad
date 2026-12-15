#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The bundle checks' timing alarm (mitcad#4803).

Reads the check history (a SQLite database of every bundle check: its
checks, test names and per-test rows; the recorder is the check machine's
own) and finds the tests that became clearly slower. Each such test is
filed once as a ready ticket naming the test, its known-good and current
seconds and the commit window, through a command given after `--` (its
arguments may hold `{title}` and `{body}`, the ticket's title and the path
of a file with its text). Without a command it prints what it would file.

The rule (each a flag):

- A test's runs: its passing rows (`ok`, `passed`) in full checks
  (`--kinds`, default `full,full-again`; a recheck runs a few tests
  under other conditions) that did not stop, fail to build or stay
  unfinished.
- Now: the median of its last `--recent` (3) runs, the last of them within
  `--fresh-days` (3) of the newest check in the history.
- Known-good: the median of its runs in the `--baseline-days` (14) before
  the first of those, at least `--baseline-min` (5) of them.
- The alarm: now is at least `--rise` (0.30, i.e. 30 %) and at least
  `--min-seconds` (10) above known-good. The median of three is above
  only when two of the three runs are: a single slow run (a busy node) is
  no alarm.
- Once per test: the state file (`--state`, JSON) keeps each test filed;
  a filing that fails is tried again by the next run.
- More than `--flood` (10) tests at once: one ticket names them all, as a
  slowdown of so many is the machines' or the runner's, not each test's.
- `--reset` (mitcad#4883) starts the known-good afresh: it keeps the newest
  check's start in the state file and files nothing; from then on only the
  runs of later checks count (so the alarm is quiet until a test has
  `--baseline-min` plus `--recent` of them). For going live on a history
  whose old drift would otherwise be filed with a commit window of its last
  few checks; the tests filed so far stay filed.

What ran beside each run (mitcad#4937): a ticket names, for each run in
its table, the cores the other tests of the same check kept busy on the
same host while it ran (their CPU time over their wall time, times their
overlap with it; from the history's start, wall, CPU and host columns), and
the medians of that load beside the known-good and the last runs. When the
last runs ran beside at least `--busy-gap` (6) more busy cores, the ticket
says to look at the placement first: in the bundle checks of 14.12.2026 a
single-threaded test on a node of 20 threads took two to three times its
known-good wall and CPU time beside 13 to 17 busy cores, and its known-good
time on an idle node, so most of the tests then filed had slowed by where
they ran, not by their own code. The rule itself is unchanged: the load is
reported, never subtracted.

Exit 0 when every alarm was filed (or none was found), 1 when a filing
failed, 2 for a database or state that does not read.
"""

import argparse
import json
import os
import sqlite3
import statistics
import subprocess
import sys
import time

DAY = 86400.0
PASSED = ("ok", "passed")
BROKEN = ("stopped", "build-failed", "unfinished")


def parse_args(argv):
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--db", required=True, help="the check history (SQLite)")
    p.add_argument("--state", required=True, help="the tests filed so far (JSON)")
    p.add_argument("--kinds", default="full,full-again")
    p.add_argument("--recent", type=int, default=3)
    p.add_argument("--fresh-days", type=float, default=3.0)
    p.add_argument("--baseline-days", type=float, default=14.0)
    p.add_argument("--baseline-min", type=int, default=5)
    p.add_argument("--rise", type=float, default=0.30)
    p.add_argument("--min-seconds", type=float, default=10.0)
    p.add_argument("--flood", type=int, default=10)
    p.add_argument("--busy-gap", type=float, default=6.0,
                   help="busy cores beside the last runs above the known-good ones that point at the placement")
    p.add_argument("--reset", action="store_true",
                   help="count only the runs of checks after the newest one from now on; file nothing")
    p.add_argument("command", nargs=argparse.REMAINDER,
                   help="after --: the filing command, with {title} and {body}")
    args = p.parse_args(argv)
    if args.command and args.command[0] == "--":
        args.command = args.command[1:]
    return args


def load_runs(db, kinds, since):
    """{(kind, name): [run, ...]} in the order of the checks, a run a dict."""
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    try:
        marks = ",".join("?" * len(kinds))
        rows = con.execute(
            f"""SELECT c.id, c.bundle, c.sha, c.start, c.tickets, t.kind, n.name, t.wall, t.host, t.start
                FROM tests t JOIN checks c ON c.id = t.check_id JOIN names n ON n.id = t.name_id
                WHERE c.kind IN ({marks}) AND c.result NOT IN ({",".join("?" * len(BROKEN))})
                  AND t.result IN ({",".join("?" * len(PASSED))}) AND t.wall > 0 AND c.start >= ?
                ORDER BY c.start, c.id""",
            (*kinds, *BROKEN, *PASSED, since)).fetchall()
        newest = con.execute("SELECT MAX(start) FROM checks").fetchone()[0]
    finally:
        con.close()
    runs = {}
    for check, bundle, sha, start, tickets, kind, name, wall, host, offset in rows:
        runs.setdefault((kind, name), []).append({
            "check": check, "bundle": bundle or "", "sha": sha or "", "start": start,
            "tickets": tickets or "[]", "wall": wall, "host": host or "", "offset": offset})
    return runs, newest


def busy_beside(db, key, runs):
    """Sets each run's `beside`: the cores the check's other tests kept busy on
    its host while it ran (their CPU time over their wall time, times the
    share of its run they overlapped), or None where the history lacks its
    start or host (mitcad#4937)."""
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    tables = {}
    try:
        for r in runs:
            r["beside"] = None
            if r.get("offset") is None or not r["host"] or not r["wall"]:
                continue
            if r["check"] not in tables:
                tables[r["check"]] = con.execute(
                    """SELECT t.kind, n.name, t.host, t.start, t.wall, t.cpu
                       FROM tests t JOIN names n ON n.id = t.name_id
                       WHERE t.check_id = ? AND t.start IS NOT NULL AND t.wall > 0
                         AND t.cpu IS NOT NULL""", (r["check"],)).fetchall()
            begin, end = r["offset"], r["offset"] + r["wall"]
            busy = 0.0
            for kind, name, host, start, wall, cpu in tables[r["check"]]:
                if host != r["host"] or (kind, name) == key:
                    continue
                overlap = min(end, start + wall) - max(begin, start)
                if overlap > 0:
                    busy += cpu / wall * overlap / r["wall"]
            r["beside"] = busy
    finally:
        con.close()


def median_beside(runs):
    known = [r["beside"] for r in runs if r.get("beside") is not None]
    return statistics.median(known) if known else None


def cores(value):
    return "-" if value is None else f"{value:.1f}"


def alarm(runs, newest, a):
    """The finding of one test's runs, or None."""
    if len(runs) < a.recent + a.baseline_min:
        return None
    recent = runs[-a.recent:]
    if newest is not None and recent[-1]["start"] < newest - a.fresh_days * DAY:
        return None
    first = recent[0]["start"]
    baseline = [r for r in runs[:-a.recent] if r["start"] >= first - a.baseline_days * DAY]
    if len(baseline) < a.baseline_min:
        return None
    then = statistics.median(r["wall"] for r in baseline)
    now = statistics.median(r["wall"] for r in recent)
    threshold = max(then * (1.0 + a.rise), then + a.min_seconds)
    if now < threshold:
        return None
    # The commit window: from the last run before the first slow one.
    slow = next(i for i, r in enumerate(recent) if r["wall"] >= threshold)
    good = recent[slow - 1] if slow > 0 else baseline[-1]
    return {"then": then, "now": now, "baseline": len(baseline), "good": good,
            "slow": recent[slow], "recent": recent, "base_runs": baseline}


def placement(f, a):
    """The load beside the known-good and the last runs in words, and whether
    the last runs' is at least `--busy-gap` cores higher."""
    then, now = median_beside(f["base_runs"]), median_beside(f["recent"])
    if then is None or now is None:
        return ("The history has no start times or hosts for some of these runs, so the load "
                "beside them is not known."), False
    text = (f"On their hosts the other tests kept a median of {now:.1f} cores busy beside its "
            f"last runs and {then:.1f} beside its known-good ones.")
    return text, now - then >= a.busy_gap


def checks_between(db, good, slow):
    """The checks from just after the last good one to the first slow one."""
    con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    try:
        return con.execute(
            "SELECT bundle, sha, tickets FROM checks WHERE start > ? AND start <= ? ORDER BY start, id",
            (good["start"], slow["start"])).fetchall()
    finally:
        con.close()


def utc(seconds):
    return time.strftime("%Y-%m-%d %H:%M", time.gmtime(seconds))


def tickets_of(text):
    try:
        return [str(t) for t in json.loads(text or "[]")]
    except ValueError:
        return []


def ticket_one(key, f, between, a):
    kind, name = key
    rise = round(100.0 * (f["now"] / f["then"] - 1.0))
    title = f"Timing alarm: {name} slowed from {f['then']:.0f} s to {f['now']:.0f} s in bundle checks"
    rows = [f["good"]] + [r for r in f["recent"] if r is not f["good"]]
    table = ["| Check | Bundle | Commit | Started (UTC) | Seconds | Host | Busy cores beside |",
             "|---|---|---|---|---|---|---|"]
    for r in rows:
        mark = " (last before the slowdown)" if r is f["good"] else ""
        table.append(f"| {r['check']}{mark} | {r['bundle']} | `{r['sha']}` | {utc(r['start'])} "
                     f"| {r['wall']:.0f} | {r['host']} | {cores(r.get('beside'))} |")
    load, placed = placement(f, a)
    if placed:
        load += (" Its last runs ran beside clearly more load than its known-good ones: look at "
                 "the placement first (mitcad#4937: a single-threaded test on a node of 20 threads "
                 "took two to three times its wall and CPU time beside 13 to 17 busy cores, and "
                 "its known-good time on an idle node).")
    bundles = []
    for bundle, sha, tickets in between[:20]:
        named = ", ".join(tickets_of(tickets)) or "no tickets"
        bundles.append(f"- {bundle or '?'} (`{sha or '?'}`): {named}")
    if len(between) > 20:
        bundles.append(f"- and {len(between) - 20} more checks")
    body = "\n".join([
        "Base and target branch: `dev`",
        "",
        f"A timing alarm from the bundle check history (`tools/check-timing-alarm.py`, mitcad#4803). "
        f"The {kind} test `{name}` slowed: the median of its last {a.recent} passing runs in full "
        f"bundle checks is {f['now']:.0f} s, against a known-good median of {f['then']:.0f} s over "
        f"its {f['baseline']} passing runs in the {a.baseline_days:g} days before (+{rise} %; the "
        f"alarm's rule: at least {100 * a.rise:.0f} % and {a.min_seconds:g} s above).",
        "",
        *table,
        "",
        load,
        "",
        f"Commit window: from `{f['good']['sha']}` ({f['good']['bundle']}, the last check before "
        f"the slowdown) to `{f['slow']['sha']}` ({f['slow']['bundle']}, the first slow one). The "
        "checks in between with their tickets:",
        "",
        *bundles,
        "",
        "## Wanted",
        f"- [ ] Find what made `{name}` slower in that window and fix it. A slower test is a "
        "finding to fix, never a reason to loosen a limit or move the test away.",
        "",
        "## Done when",
        f"The median of `{name}` over three bundle checks is back within {100 * a.rise:.0f} % of "
        f"{f['then']:.0f} s.",
        "",
    ])
    return title, body


def ticket_flood(found, a):
    title = f"Timing alarm: {len(found)} tests slowed at once in bundle checks"
    lines = ["| Test | Kind | Known-good s | Now s | Last before | First slow "
             "| Busy cores beside then / now |",
             "|---|---|---|---|---|---|---|"]
    placed = 0
    for (kind, name), f in sorted(found.items(), key=lambda kv: kv[1]["then"] - kv[1]["now"]):
        placed += placement(f, a)[1]
        lines.append(f"| `{name}` | {kind} | {f['then']:.0f} | {f['now']:.0f} "
                     f"| {f['good']['bundle']} `{f['good']['sha']}` "
                     f"| {f['slow']['bundle']} `{f['slow']['sha']}` "
                     f"| {cores(median_beside(f['base_runs']))} / {cores(median_beside(f['recent']))} |")
    body = "\n".join([
        "Base and target branch: `dev`",
        "",
        f"A timing alarm from the bundle check history (`tools/check-timing-alarm.py`, mitcad#4803): "
        f"{len(found)} tests became at least {100 * a.rise:.0f} % and {a.min_seconds:g} s slower at "
        f"once (the median of their last {a.recent} passing runs against their known-good median "
        f"of the {a.baseline_days:g} days before). So many at once points at the machines, the "
        "nodes or the test runner rather than at each test.",
        "",
        *lines,
        "",
        f"Busy cores beside: the medians of the cores the other tests kept busy on a run's host "
        f"while it ran, over the known-good and the last runs (- where the history lacks start "
        f"times or hosts). {placed} of the {len(found)} tests ran their last runs beside at least "
        f"{a.busy_gap:g} more busy cores than their known-good ones: look at the placement first "
        "for those (mitcad#4937).",
        "",
        "## Wanted",
        "- [ ] Find the common cause (a node, the runner's placement, a shared build change) and "
        "fix it; a slower test is a finding to fix, never a reason to loosen a limit.",
        "",
        "## Done when",
        "The listed tests' medians over three bundle checks are back within "
        f"{100 * a.rise:.0f} % of their known-good seconds.",
        "",
    ])
    return title, body


def file_ticket(a, title, body):
    """Runs the filing command; its output, or None when it failed."""
    path = os.path.join(os.path.dirname(os.path.abspath(a.state)), "timing-alarm-body.md")
    with open(path, "w", encoding="utf-8") as out:
        out.write(body)
    if not a.command:
        print(f"would file: {title}\n{body}")
        return ""
    command = [arg.replace("{title}", title).replace("{body}", path) for arg in a.command]
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=300, check=False)
    except (OSError, subprocess.TimeoutExpired) as e:
        print(f"check-timing-alarm: the filing command did not run: {e}", file=sys.stderr)
        return None
    if done.returncode != 0:
        print(f"check-timing-alarm: the filing command failed (exit {done.returncode}): "
              f"{done.stderr.strip()[-500:]}", file=sys.stderr)
        return None
    return done.stdout.strip()


def main(argv):
    a = parse_args(argv)
    try:
        with open(a.state, encoding="utf-8") as f:
            state = json.load(f)
    except FileNotFoundError:
        state = {}
    except (OSError, ValueError) as e:
        print(f"check-timing-alarm: the state {a.state} does not read: {e}", file=sys.stderr)
        return 2
    filed = state.setdefault("filed", {})
    kinds = [k for k in a.kinds.split(",") if k]
    try:
        con = sqlite3.connect(f"file:{a.db}?mode=ro", uri=True)
        newest = con.execute("SELECT MAX(start) FROM checks").fetchone()[0]
        con.close()
        since = (newest or 0) - (a.baseline_days + a.fresh_days + 30.0) * DAY
        if not a.reset:
            runs, newest = load_runs(a.db, kinds, since)
    except sqlite3.Error as e:
        print(f"check-timing-alarm: the history {a.db} does not read: {e}", file=sys.stderr)
        return 2
    if a.reset:
        state["reset"] = {"at": time.time(), "after": newest or 0}
        write_state(a.state, state)
        print(f"check-timing-alarm: reset; only checks started after {utc(newest or 0)} UTC count")
        return 0
    # The runs of checks after the last reset only (mitcad#4883).
    after = (state.get("reset") or {}).get("after")
    found = {}
    for key, series in runs.items():
        if f"{key[0]}:{key[1]}" in filed:
            continue
        if after is not None:
            series = [r for r in series if r["start"] > after]
        f = alarm(series, newest, a)
        if f:
            found[key] = f
    if not found:
        print("check-timing-alarm: no test slowed")
        return 0
    try:
        for key, f in found.items():
            busy_beside(a.db, key, f["base_runs"] + f["recent"])
    except sqlite3.Error as e:
        print(f"check-timing-alarm: the history {a.db} does not read: {e}", file=sys.stderr)
        return 2
    if len(found) > a.flood:
        batches = [(list(found), ticket_flood(found, a))]
    else:
        batches = [([key], ticket_one(key, f, checks_between(a.db, f["good"], f["slow"]), a))
                   for key, f in sorted(found.items(), key=lambda kv: kv[1]["then"] - kv[1]["now"])]
    failed = False
    for keys, (title, body) in batches:
        answer = file_ticket(a, title, body)
        if answer is None:
            failed = True
            continue
        print(f"check-timing-alarm: filed {title}" + (f" ({answer})" if answer else ""))
        if not a.command:
            continue
        for key in keys:
            f = found[key]
            filed[f"{key[0]}:{key[1]}"] = {
                "at": time.time(), "then": round(f["then"], 1), "now": round(f["now"], 1),
                "good": f["good"]["sha"], "slow": f["slow"]["sha"], "ticket": answer}
    if a.command:
        write_state(a.state, state)
    return 1 if failed else 0


def write_state(path, state):
    temp = path + ".new"
    with open(temp, "w", encoding="utf-8") as out:
        json.dump(state, out, indent=1, sort_keys=True)
    os.replace(temp, path)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
