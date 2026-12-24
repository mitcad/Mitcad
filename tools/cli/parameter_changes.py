# SPDX-License-Identifier: MIT
"""Parameter changes of an imported design in one opening (mitcad#6052).

The tests of reported designs that change parameters opened the imported
design in a mitcad-cli process of its own for every change. Here one `run`
opens it once, changes the parameters in turn and asks for the document's
report after each change (a script's `{"query": ...}` step, its answer in
the file of `--answers`), each change taken back by `undo` before the next
one, so that every change is made on the design as imported.

Each function prints where its time went (the import's items, each change's
recompute, the slowest features), so that every check's log shows it.
"""

import json
import os
import subprocess
import time

from reported_designs import print_times

SLOW_ITEM = 1.0  # seconds: an import's item printed from this long on
SLOWEST_ITEMS = 8


def _run(command, env=None):
    started = time.monotonic()
    done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8",
                          errors="replace", env=env)
    return done.returncode, done.stdout or "", done.stderr or "", time.monotonic() - started


def import_design(cli, work, design, store=None):
    """The design imported and saved as `imported.mitcad` in `work`: that
    file and its import report, or None and the failure in words. With
    `store` (an empty folder) the import hands its results over to it
    (`import-f3d --result-store`), as the application's import does, so that
    the opening with that store does not evaluate every feature again."""
    imported = os.path.join(work, "imported.mitcad")
    report_path = os.path.join(work, "report.json")
    command = [cli, "import-f3d", design, "--save", imported, "--report", report_path,
               "--hang-limit", "600"]
    if store is not None:
        command += ["--result-store", store]
    status, out, err, seconds = _run(command)
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(out + err)
    if status != 0:
        return None, f"the import failed ({status}):\n{(out + err)[-4000:]}"
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]
    times = sorted(((float(i.get("seconds") or 0.0), str(i.get("name"))) for i in report.get("items", [])),
                   reverse=True)
    print(f"time import: {seconds:.1f} s, its items {sum(t for t, _ in times):.1f} s")
    for taken, name in times[:SLOWEST_ITEMS]:
        if taken >= SLOW_ITEM:
            print(f"  {name}: {taken:.1f} s")
    _store_lines("import", err)
    return imported, report


def _store_lines(label, err):
    for line in err.splitlines():
        if line.startswith("Result store:"):
            print(f"note {label}: {line.strip()}")


def run_changes(cli, work, imported, changes, store=None):
    """One opening of `imported` with the `changes` ([(label, [(parameter,
    value)])]) made in turn, each taken back before the next: the document's
    report as opened, {label: its report after the change} and the report
    after the last one was taken back; or None and the failure in words."""
    report = {"query": {"query": "report"}}
    script = [{"comment": "mitcad#6052: every change of one opening, each taken back."}, report]
    at = {}  # each change's label: (its first step, its report's step)
    for label, sets in changes:
        first = len(script)
        script += [{"cmd": "set_parameter", "name": name, "value": value} for name, value in sets]
        at[label] = (first, len(script))
        script.append(report)
        script += [{"cmd": "undo"} for _ in sets]
    script.append(report)
    script_path = os.path.join(work, "changes.script.json")
    answers_path = os.path.join(work, "changes.answers.json")
    with open(script_path, "w", encoding="utf-8") as f:
        json.dump(script, f, indent=1)
    command = [cli, "run", script_path, "--open", imported, "--answers", answers_path, "--json",
               "--timings"]
    if store is not None:
        command += ["--result-store", store]
    status, out, err, seconds = _run(command, dict(os.environ, MITCAD_LOG_TIMING="1"))
    with open(os.path.join(work, "changes-output.txt"), "w", encoding="utf-8") as f:
        f.write(err + out)
    print_times("the changes in one opening", seconds, err)
    _store_lines("opening", err)
    steps = {}
    for line in err.splitlines():
        # "Timing steps[3] set_parameter: 5466.20 ms"
        if line.startswith("Timing steps[") and line.endswith(" ms"):
            index, _, rest = line[len("Timing steps["):].partition("]")
            steps[int(index)] = float(rest.rsplit(":", 1)[1].split()[0]) / 1000.0
    for label, (first, asked) in at.items():
        taken = sum(steps.get(i, 0.0) for i in range(first, asked))
        print(f"time {label}: {taken:.1f} s, its report {steps.get(asked, 0.0):.1f} s, "
              f"taken back in {steps.get(asked + 1, 0.0):.1f} s")
    if status != 0:
        words = "\n".join(line for line in err.splitlines() if not line.startswith("Timing "))
        return None, f"the changes failed ({status}): {words[-3000:]}"
    with open(answers_path, encoding="utf-8") as f:
        answers = json.load(f)
    after = {label: answers[asked] for label, (_, asked) in at.items()}
    return (answers[1], after, answers[-1]), ""


def failed_features(report):
    """[(name, error)] of the features of a document report that fail."""
    return [(str(f.get("name")), str(f.get("error")))
            for f in (report.get("timeline") or {}).get("features", []) if f.get("status") == "error"]


def differing_volumes(got, wanted, tolerance):
    """The pairs of two lists of volumes, each sorted, that differ by more
    than the relative `tolerance`; a list of another length differs whole."""
    got, wanted = sorted(got), sorted(wanted)
    if len(got) != len(wanted):
        return [(got, wanted)]
    return [(g, w) for g, w in zip(got, wanted) if abs(g - w) > tolerance * max(abs(w), 1.0)]
