#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The test categories' generator (mitcad#4909): which tests move from the
bundle checks into the twice-daily category, by the approved rule, from the
evidence of the checks' history.

tools/test-categories.tsv names a test's category (tools/ctest-fingerprints.py
reads it; docs/development.md, "Test categories"). This tool proposes its
lines; a person reviews the change before it is committed.

  test-categories.py check --file F [--names LIST [--source DIR]]
      the file's lines, and with LIST (one test name a line: the ctests'
      listing and ui-<name> of the UI test scripts) every numbered group
      (<stem>.<number>, two or more members) the file does not declare,
      every listed name that no longer exists and every beginning of names
      ("<beginning>*") or declared group that fits none. Exit 1 on any.
      With DIR, the source tree, LIST is the ctests of one build
      (<build>/test-names.txt) and the UI tests are found in DIR; a row whose
      test DIR's CMake files register only with another option, platform or
      tool is printed and is no fault, and undeclared groups, which only
      `propose` asks for, are not looked for. So repo.test-categories runs it.

  test-categories.py long --evidence E.json --file F [--seconds S]
      the bundle checks' tests that have no line of their own (a beginning
      of names, "cli.*", keeps them there) and take more than S (15) seconds
      by the last 7 days' median, the longest first: a line with such a
      beginning is for short tests, so each of these needs a line of its
      own. Changes nothing. Exit 1 on any.

  test-categories.py propose --evidence E.json --file F [--mode-file M]
      [--first] [--write] [--median S] [--runs N] [--age DAYS] [--cap RATE]
      [--ctest-hours H] [--ui-hours H]
    rule C: a test moves when it is at least --age days old (since its first
    pass), ran in at least --runs full bundle checks, has a median of at
    least --median seconds, every real fault it detected was also detected by
    a test that stays in the bundle checks and ran in the last 7 days, its
    no-fix failures (no fix needed, passes on retry, failures not yet
    classified) are at most --cap of its runs (over every recorded check since
    its first pass), it has no failure of unknown cause, it ran in the last 7
    days, and it is no fixture, corpus-step or extra-slow test, nor in a
    family that never moves (NEVER). Numbered parts of a declared family
    move only as a whole, when every part in the evidence qualifies (an
    inactive part does not) and the family's detections are covered by
    tests outside it. Candidates are taken greedily, biggest bundle time
    (runs x median) first; each detection's covering test is pinned to
    bundle (a "pinned" line), so two tests covering only each other never
    both move. The cap: the twice-daily ctests sum to at most --ctest-hours
    (2) and its UI tests to at most --ui-hours (2.5) of one run, with the
    last 7 days' medians ("median7"; "median" when a test has none); a unit
    that would pass it stays in bundle. The sums are printed.
    Without --first it starts from the file's moved and pinned tests and
    only removes what no longer qualifies (or no longer exists) and adds
    what newly does; --first starts from nothing (the first list). A test
    the evidence's listing no longer names (renamed, split or removed; its
    history stays in the evidence) is never proposed, and a moved line of
    it is removed.
    It moves tests out of bundle checks that hold every test by default, so
    a file with lines for beginnings of names (the default "*", "cli.*") is
    refused: there the bundle's tests are the list.
    Prints the proposal; --write writes the file, only when the mode
    file (one word: off, shadow or on; missing: off) says "on", or with
    --first in any mode. Exit 1 when it refuses (an undeclared numbered
    group in the evidence's listing, a line for a beginning of names, or
    --write outside "on").

The evidence (JSON, written by the check machine's history tools):
  {"now": EPOCH, "listing": [NAME, ...],
   "tests": {ID: {"name": NAME, "kind": "ctest"|"ui"|"corpus",
                  "first_pass": EPOCH|null, "bundle_runs": N, "median": S,
                  "median7": S (the last 7 days' median; optional),
                  "runs": N, "nofix": N, "unknown": N, "active": BOOL,
                  "fixture": BOOL, "extra_slow": BOOL,
                  "detections": [{"sharers": [ID, ...]}, ...]}}}
ID is "<kind>:<name>"; a UI test's NAME is ui-<name>. "detections" are the
test's real detections since its first pass, each with the other tests that
detected the same fault.
"""

import argparse
import glob
import importlib.util
import json
import os
import re
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
_SPEC = importlib.util.spec_from_file_location("ctest_fingerprints", os.path.join(HERE, "ctest-fingerprints.py"))
fingerprints = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(fingerprints)

DAY = 86400.0
# Families that never move: shards of the test with the most unique
# detections, a corpus step's shards, and a family that alone is over the
# cap when run unscoped (it stays in bundle until it has a budget of its own).
NEVER = ("f3d.corpus_designs.", "iam.corpus_reorient.", "sldprt.corpus.")
PINNED = "pinned: "
MODES = ("off", "shadow", "on")


def read_mode(path):
    """The mode file's word; a missing or unreadable file is "off"."""
    try:
        with open(path, encoding="utf-8") as f:
            word = f.read().split()
    except (OSError, TypeError):
        return "off"
    return word[0] if word and word[0] in MODES else "off"


def numbered_groups(names):
    """{stem: [names]} of the <stem>.<number> groups with two or more members."""
    groups = {}
    for name in names:
        m = fingerprints.NUMBERED.match(name)
        if m:
            groups.setdefault(m.group(1), []).append(name)
    return {stem: sorted(members) for stem, members in groups.items() if len(members) >= 2}


def undeclared(categories, names):
    return sorted(stem for stem in numbered_groups(names) if stem not in categories.groups)


# A CMake file that registers tests: add_test, or a function of the project
# named for it (mitcad_cargo_test, mitcad_sldprt_nist_test, ...).
REGISTERS = re.compile(r"\badd_test\s*\(|_tests?\s*\(", re.IGNORECASE)
COMMENT = re.compile(r"(^|\s)#.*$", re.MULTILINE)
VARIABLE = re.compile(r"\$\{[^}]*\}")


def ui_tests(source):
    """The UI tests' names, ui-<name>, by their scripts in the source tree."""
    scripts = glob.glob(os.path.join(glob.escape(source), "tools", "ui-*-test.sh"))
    return {os.path.basename(path)[:-len("-test.sh")] for path in scripts}


def registering_words(source):
    """The words of each CMake file of the source tree that registers tests,
    a set per file (comments, other projects' files and build trees left out)."""
    for folder, dirs, files in os.walk(source):
        if "CMakeCache.txt" in files:
            dirs[:] = []
            continue
        dirs[:] = [d for d in dirs if not d.startswith(".") and d not in ("build", "target", "third_party")]
        for name in files:
            if name == "CMakeLists.txt" or name.endswith(".cmake"):
                with open(os.path.join(folder, name), encoding="utf-8", errors="replace") as f:
                    text = COMMENT.sub("", f.read())
                if REGISTERS.search(text):
                    yield set(re.split(r"[\s()\"';]+", text))


def registers(word, words, row, names):
    """Whether a CMake file's word is the name that a row's tests are
    registered by, in a place that this build (its tests: names) passed over.
    A place that did register tests, only none that the row fits, is none: the
    row's test was renamed, split or removed there."""
    parts = VARIABLE.split(word)
    if "." not in parts[0]:
        return False
    if row.endswith("*") and parts[0].startswith(row[:-1]):
        return True
    name = row.rstrip("*").rstrip(".")
    if len(parts) == 1:
        return (name + ".").startswith(word + ".") and not any((n + ".").startswith(word + ".") for n in names)
    pattern = re.compile("(.+)".join(re.escape(p) for p in parts))
    values = pattern.fullmatch(name)
    # One of a loop's parts may be left out alone: its own word is still there.
    return bool(values) and (words.issuperset(values.groups()) or not any(pattern.fullmatch(n) for n in names))


def registered_elsewhere(rows, names, source):
    """Those of the rows without a test in this build whose tests the source
    tree's CMake files register with another option, platform or tool."""
    found = set()
    # A word can only be a row's when both begin alike up to the first dot.
    # Without this a build that leaves many tests out compares every word of
    # every file with every row.
    kinds = {}
    for row in rows:
        kinds.setdefault(row.partition(".")[0], set()).add(row)
    for words in registering_words(source):
        for word in words:
            for row in kinds.get(word.partition(".")[0], set()) - found:
                if registers(word, words, row, names):
                    found.add(row)
    return found


def check(args):
    with open(args.file, encoding="utf-8") as f:
        categories = fingerprints.Categories(f.read())
    problems = list(categories.problems)
    left_out = set()
    if args.names:
        with open(args.names, encoding="utf-8") as f:
            names = {line.strip() for line in f if line.strip()}
        if args.source:
            names |= ui_tests(args.source)
        else:
            problems += [f"the numbered group {stem}.* is not declared (family or distinct)"
                         for stem in undeclared(categories, names)]
        unfit = {name: f"{name} is listed but no longer exists" for name in sorted(categories.names)
                 if name not in names}
        beginnings = set(categories.patterns) | {stem + "." for stem in categories.groups}
        unfit.update((beginning + "*", f"{beginning}* fits no test") for beginning in sorted(beginnings)
                     if not any(name.startswith(beginning) for name in names))
        if args.source and unfit:
            left_out = registered_elsewhere(set(unfit), names, args.source)
        problems += [problem for row, problem in unfit.items() if row not in left_out]
    for row in sorted(left_out):
        print(f"{row}: left out by this build, registered with another option, platform or tool")
    for p in problems:
        print(p)
    if not problems:
        print(f"{args.file}: {len(categories.names)} tests and {len(categories.families)} families listed, "
              f"{len(categories.groups)} groups declared, {len(categories.patterns)} beginnings of names")
    return 1 if problems else 0


def long_tests(evidence, categories, seconds):
    """[(seconds, name), ...] of the bundle checks' tests without a line of
    their own that take longer than seconds, the longest first."""
    names = existing(evidence)
    out = []
    for t in evidence["tests"].values():
        name = t["name"]
        m = fingerprints.NUMBERED.match(name)
        own = name in categories.names or (m and m.group(1) in categories.families)
        if t.get("kind") in ("ctest", "ui") and not own and categories.of(name) == "bundle" and \
                (names is None or name in names) and run_seconds(t) > seconds:
            out.append((run_seconds(t), name))
    return sorted(out, key=lambda x: (-x[0], x[1]))


class Rule:
    def __init__(self, median=30.0, runs=50, age=14.0, cap=0.005, ctest_hours=2.0, ui_hours=2.5):
        self.median, self.runs, self.age, self.cap = median, runs, age, cap
        self.hours = {"ctest": ctest_hours, "ui": ui_hours}


def run_seconds(test):
    """A test's share of one twice-daily run: its last 7 days' median."""
    value = test.get("median7")
    return float(value if value is not None else test.get("median", 0.0))


def sums(tests, moved):
    """{kind: seconds} of one run of the moved tests."""
    out = {"ctest": 0.0, "ui": 0.0}
    for t in moved:
        if t in tests:
            kind = tests[t].get("kind")
            out[kind] = out.get(kind, 0.0) + run_seconds(tests[t])
    return out


def qualifies(test, rule, now):
    """Rule C's conditions of a test of its own (not the coverage): (ok, why not)."""
    if test.get("kind") not in ("ctest", "ui"):
        return False, "corpus step"
    if test.get("fixture"):
        return False, "fixture"
    if test.get("extra_slow"):
        return False, "extra-slow"
    if test["name"].startswith(NEVER):
        return False, "a family that never moves"
    if not test.get("active"):
        return False, "not run in the last 7 days"
    first = test.get("first_pass")
    if first is None or first > now - rule.age * DAY:
        return False, f"younger than {rule.age:g} days"
    if test.get("bundle_runs", 0) < rule.runs:
        return False, f"{test.get('bundle_runs', 0)} full bundle runs"
    if test.get("median", 0.0) < rule.median:
        return False, f"median {test.get('median', 0.0):.0f} s"
    if test.get("unknown", 0):
        return False, "a failure of unknown cause"
    runs = test.get("runs", 0)
    rate = test.get("nofix", 0) / runs if runs else 1.0
    if rate > rule.cap:
        return False, f"no-fix rate {100 * rate:.2f} %"
    return True, ""


def existing(evidence):
    """The names of the evidence's test listing (the tests that exist now), or
    None when the evidence has no listing (then every test counts as
    existing)."""
    listing = evidence.get("listing")
    return set(listing) if listing else None


def units_of(tests, categories, now, rule, names=None):
    """{unit key: [ids]}: a test alone, or a declared family's parts (a
    family only when every part in the evidence qualifies), and {unit: why
    not}. With names (the listing), a test no longer listed (renamed, split
    or removed: its history stays in the evidence) is no candidate, and a
    family consists of its listed parts."""
    units, why = {}, {}
    families = {}
    for tid, t in tests.items():
        if names is not None and t["name"] not in names:
            why[t["name"]] = "no longer exists (not in the test listing)"
            continue
        m = fingerprints.NUMBERED.match(t["name"])
        if m and categories.groups.get(m.group(1)) == "family":
            families.setdefault(m.group(1) + ".*", []).append(tid)
            continue
        ok, reason = qualifies(t, rule, now)
        if ok:
            units[t["name"]] = [tid]
        else:
            why[t["name"]] = reason
    for key, members in families.items():
        parts = sorted(members)
        if key.startswith(NEVER):
            why[key] = "a family that never moves"
            continue
        bad = [(tests[tid]["name"], qualifies(tests[tid], rule, now)[1]) for tid in parts
               if not qualifies(tests[tid], rule, now)[0]]
        if bad:
            why[key] = f"{bad[0][0]}: {bad[0][1]}"
        else:
            units[key] = parts
    return units, why


def greedy(tests, units, moved, pinned, why, rule):
    """Rule C's greedy over the units not yet moved; moved and pinned (sets
    of ids) grow in place, within the rule's cap. Returns the keys of the
    units it moved."""
    order = sorted(units.items(), key=lambda kv: (
        -sum(tests[t]["bundle_runs"] * tests[t]["median"] for t in kv[1]), kv[0]))
    candidates = {t for _, u in units.items() for t in u}
    added = []
    for key, unit in order:
        if all(t in moved for t in unit):
            continue
        if any(t in pinned for t in unit):
            why.setdefault(key, "pinned: it covers a moved test")
            continue
        need, ok = [], True
        for t in unit:
            for d in tests[t].get("detections", []):
                stay = sorted(o for o in d.get("sharers", []) if o not in unit and o not in moved
                              and tests.get(o, {}).get("active"))
                if not stay:
                    ok = False
                    why[key] = f"{tests[t]['name']}: a real fault no staying test detected"
                    break
                need.append(stay)
            if not ok:
                break
        if not ok:
            continue
        total, unit_sums = sums(tests, moved), sums(tests, unit)
        over = [k for k, v in unit_sums.items() if v and total.get(k, 0.0) + v > rule.hours.get(k, 0.0) * 3600]
        if over:
            why[key] = f"the cap: {over[0]} tests would sum to " \
                       f"{(total[over[0]] + unit_sums[over[0]]) / 3600:.2f} h a run " \
                       f"(at most {rule.hours[over[0]]:g} h)"
            continue
        for stay in need:
            if any(o in pinned for o in stay):
                continue
            outside = [o for o in stay if o not in candidates]
            pinned.add(outside[0] if outside else stay[0])
        moved.update(unit)
        added.append(key)
    return added


def still_covered(tests, unit, moved, pinned):
    """A moved unit's detections each have an active staying sharer: (ok,
    the sharers to keep pinned)."""
    keep = set()
    for t in unit:
        for d in tests[t].get("detections", []):
            stay = sorted(o for o in d.get("sharers", []) if o not in unit and o not in moved
                          and tests.get(o, {}).get("active"))
            if not stay:
                return False, set()
            pick = [o for o in stay if o in pinned]
            keep.add(pick[0] if pick else stay[0])
    return True, keep


def propose(evidence, categories, rule, first=False):
    """The proposal: {"moved": {key: reason}, "pinned": {name: reason},
    "added": [keys], "removed": {key: why}, "why_not": {key: why}}."""
    now = evidence.get("now", time.time())
    tests = evidence["tests"]
    names = existing(evidence)
    if names is not None:
        # A test that no longer exists covers nothing: as a sharer it counts
        # as a test that did not run in the last 7 days.
        tests = {tid: t if t["name"] in names else dict(t, active=False) for tid, t in tests.items()}
    by_name = {t["name"]: tid for tid, t in tests.items() if names is None or t["name"] in names}
    units, why = units_of(tests, categories, now, rule, names)
    moved, pinned, removed = set(), set(), {}
    if not first:
        current = {name: [by_name[name]] if name in by_name else [] for name, c in categories.names.items()
                   if c == "twice-daily"}
        for stem, c in categories.families.items():
            if c == "twice-daily":
                current[stem + ".*"] = sorted(tid for tid, t in tests.items()
                                              if t["name"].startswith(stem + ".")
                                              and fingerprints.NUMBERED.match(t["name"])
                                              and (names is None or t["name"] in names))
        for name, c in categories.names.items():
            if c == "bundle" and name in by_name:
                pinned.add(by_name[name])
        for key, unit in sorted(current.items()):
            if not unit:
                removed[key] = "no longer exists"
            elif key not in units:
                removed[key] = why.get(key, "no longer qualifies")
            else:
                moved.update(unit)
        for key, unit in sorted(current.items()):
            if key in removed or not unit:
                continue
            ok, keep = still_covered(tests, unit, moved, pinned)
            if not ok:
                removed[key] = "a real fault no staying test detected"
                moved.difference_update(unit)
            else:
                pinned.update(keep)
        # A pin that covers nothing moved any more goes.
        needed = set()
        for key, unit in current.items():
            if key not in removed and unit:
                needed |= still_covered(tests, unit, moved, pinned)[1]
        pinned &= needed
    added = greedy(tests, {k: u for k, u in units.items() if k not in removed}, moved, pinned, why, rule)
    reasons = {}
    for key, unit in units.items():
        if all(t in moved for t in unit):
            runs = sum(tests[t]["runs"] for t in unit)
            nofix = sum(tests[t]["nofix"] for t in unit)
            reasons[key] = (f"rule C: median {min(tests[t]['median'] for t in unit):.0f} s, "
                            f"{min(tests[t]['bundle_runs'] for t in unit)} bundle runs, "
                            f"no-fix {nofix}/{runs}" + (f", {len(unit)} parts" if len(unit) > 1 else ""))
    covers = {}
    for key, unit in units.items():
        if key in reasons:
            for t in unit:
                for d in tests[t].get("detections", []):
                    for o in d.get("sharers", []):
                        if o in pinned:
                            covers.setdefault(tests[o]["name"], set()).add(key)
    pins = {tests[o]["name"]: PINNED + "covers " + ", ".join(sorted(covers.get(tests[o]["name"], ())))
            for o in pinned if o in tests}
    hours = {k: v / 3600 for k, v in sums(tests, moved).items()}
    return {"moved": reasons, "pinned": pins, "added": added, "removed": removed,
            "why_not": {k: v for k, v in why.items() if k not in reasons},
            "hours": hours, "cap": dict(rule.hours)}


def write_file(path, text, result, today):
    """The categories file with its comments and group declarations kept and
    its category lines replaced by the proposal's (kept lines keep their
    date)."""
    since = {}
    keep = []
    for line in text.splitlines():
        fields = line.split("\t")
        if line.strip() and not line.lstrip().startswith("#") and len(fields) > 1 and \
                fields[1].strip() in fingerprints.CATEGORIES:
            since[(fields[0].strip(), fields[1].strip())] = fields[2].strip() if len(fields) > 2 else today
            continue
        keep.append(line)
    lines = []
    for key, reason in sorted(result["moved"].items()):
        lines.append(f"{key}\ttwice-daily\t{since.get((key, 'twice-daily'), today)}\t{reason}")
    for name, reason in sorted(result["pinned"].items()):
        lines.append(f"{name}\tbundle\t{since.get((name, 'bundle'), today)}\t{reason}")
    with open(path, "w", encoding="utf-8") as f:
        f.write("\n".join(keep + lines) + "\n")


def report(result, out=None):
    out = out or sys.stdout
    out.write(f"moved: {len(result['moved'])}, pinned: {len(result['pinned'])}, "
              f"added: {len(result['added'])}, removed: {len(result['removed'])}\n")
    if "hours" in result:
        out.write("one run: " + ", ".join(
            f"{result['hours'].get(k, 0.0):.2f} {k}-hours (cap {result['cap'][k]:g})" for k in ("ctest", "ui"))
            + "\n")
        for k in ("ctest", "ui"):
            if result["hours"].get(k, 0.0) > result["cap"][k] + 1e-9:
                out.write(f"over the cap: the {k} tests already moved sum to {result['hours'][k]:.2f} h; "
                          "nothing of that kind was added\n")
    for key in result["added"]:
        out.write(f"+ {key}\ttwice-daily\t{result['moved'][key]}\n")
    for key, why in sorted(result["removed"].items()):
        out.write(f"- {key}\tback to bundle\t{why}\n")
    for name, reason in sorted(result["pinned"].items()):
        out.write(f"= {name}\tbundle\t{reason}\n")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="action", required=True)
    c = sub.add_parser("check")
    c.add_argument("--file", required=True)
    c.add_argument("--names")
    c.add_argument("--source")
    p = sub.add_parser("propose")
    p.add_argument("--evidence", required=True)
    p.add_argument("--file", required=True)
    p.add_argument("--mode-file")
    p.add_argument("--first", action="store_true")
    p.add_argument("--write", action="store_true")
    p.add_argument("--median", type=float, default=30.0)
    p.add_argument("--runs", type=int, default=50)
    p.add_argument("--age", type=float, default=14.0)
    p.add_argument("--cap", type=float, default=0.005)
    p.add_argument("--ctest-hours", type=float, default=2.0)
    p.add_argument("--ui-hours", type=float, default=2.5)
    g = sub.add_parser("long")
    g.add_argument("--evidence", required=True)
    g.add_argument("--file", required=True)
    g.add_argument("--seconds", type=float, default=15.0)
    args = parser.parse_args(argv)
    if args.action == "check":
        return check(args)
    with open(args.evidence, encoding="utf-8") as f:
        evidence = json.load(f)
    with open(args.file, encoding="utf-8") as f:
        text = f.read()
    categories = fingerprints.Categories(text)
    if categories.problems:
        print("refused: the categories file has lines that say nothing valid: " + "; ".join(categories.problems))
        return 1
    if args.action == "long":
        found = long_tests(evidence, categories, args.seconds)
        for seconds, name in found:
            print(f"{name}\t{seconds:.0f} s")
        return 1 if found else 0
    if categories.patterns:
        print("refused: the file has lines for beginnings of names (" +
              ", ".join(b + "*" for b in sorted(categories.patterns)) + "): the bundle's tests are the list there")
        return 1
    missing = undeclared(categories, evidence.get("listing", []))
    if missing:
        print("refused: numbered groups not declared family or distinct in the file: "
              + ", ".join(m + ".*" for m in missing))
        return 1
    result = propose(evidence, categories, Rule(args.median, args.runs, args.age, args.cap, args.ctest_hours, args.ui_hours), first=args.first)
    report(result)
    if args.write:
        mode = read_mode(args.mode_file)
        if mode != "on" and not args.first:
            print(f"refused: the mode is {mode}: weekly proposals are written only in mode on "
                  "(the proposal is printed above)")
            return 1
        write_file(args.file, text, result, time.strftime("%Y-%m-%d", time.localtime(evidence.get("now"))))
        print(f"written: {args.file}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
