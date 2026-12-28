# SPDX-License-Identifier: MIT
"""The fillets, chamfer and shell of GitHub #1840's parts of 2006
(mitcad#5923; never committed): in the reporter's ZIP attachment in
`github-1840/` under MITCAD_MITCAD_REPORTED, the archive and the parts found
by their content ids (the first 8 hex digits of their SHA-256). Both parts
are the block of GitHub #1657 (50 x 50 x 30 mm, a 20 mm through hole) with
its upright edges rounded 10 mm, its front face's edges 2 mm, its back
face's edges chamfered 2 mm at 45 degrees and a cut 10 mm deep; the second
one shelled 2 mm inwards, its back face open.

The first part imported with mitcad-cli import-sldprt --check --save
--report: the history is replayed and kept (every stored body matched, no
body replaced or added), with two fillets and a chamfer translated, as the
timeline's features of the file's names, each without an error. Then, in
one opening (parameter_changes.py), each value is edited on its own (the
10 mm radius to 8 mm, the 2 mm one to 1.5 mm, the chamfer's distance to
1.5 mm and its angle to 40 degrees) and the edit undone before the next:
every feature rebuilds without an error, still one body, of another volume;
after the last undo the volume is the imported one again. The first of the
edits is also made on its own, saved and opened again: the same volume.

The second part the same way (mitcad#6107): its shell a feature too, the
one body of the volume the file stores; its wall edited to 1.5 mm and the
2 mm fillet under the shell to 1.5 mm, narrower than the wall. Before, the
2 mm wall was built, but measuring the 2 mm rounding that closes up in it
raised an error of the geometry kernel's (port patch 6107): the shell was
refused and the stored body came in alone.

The third part (mitcad#6212), a sheet metal plate 1.5 mm thick with a
sketched bend of 90 degrees, is imported and checked the same way: its base
flange and its bend translated, the replayed body the stored one, the
K-factor of its sheet metal rules the file's, the bend's angle edited to 60
degrees and the edit undone, and saved and reopened.

Skipped when the variable is not set or the folder holds no such archive.

python3 sldprt-history-older-blends-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import subprocess
import sys
import zipfile

from parameter_changes import run_changes
from reported_designs import check, load, run, value

FOLDER = "github-1840"
ARCHIVE = "2ca894ca"  # the reporter's archive
FILLETED = "cec3e2a4"  # the block with its fillets, chamfer and cut
SHELLED = "d680263b"  # the same block shelled
SHEET = "7c50d4fe"  # the sheet metal plate with a sketched bend
SKIP = "sldprt history older blends: skipped"
# The features edited and their values: (name, the value as imported, as
# edited); lengths in mm, angles in degrees. A part's first edit is also
# saved and reopened.
EDITS = [
    ("ﾌｨﾚｯﾄ" + "1", "length", 10.0, 8.0),
    ("ﾌｨﾚｯﾄ" + "2", "length", 2.0, 1.5),
    ("面取り" + "1", "length", 2.0, 1.5),
    ("面取り" + "1", "angle", 45.0, 40.0),
]
# The shelled part's: its wall, and the fillet under it narrower than the
# wall (the others are the first part's).
SHELL = "ｼｪﾙ" + "2"
SHELL_EDITS = [
    (SHELL, "length", 2.0, 1.5),
    ("ﾌｨﾚｯﾄ" + "2", "length", 2.0, 1.5),
]
# The volume of the shelled part's stored body, mm3.
SHELLED_VOLUME = 18731.031782
# The sheet metal part's bend (mitcad#6212). (Its radius is not edited: with
# the K-factor kept, it leaves the volume as it is.)
SHEET_EDITS = [("ｽｹｯﾁ ﾍﾞﾝﾄﾞ" + "2", "angle", 90.0, 60.0)]
# The relative volume difference within which two rebuilds agree.
SAME = 1e-6


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_parts(work):
    """The three parts unpacked into `work` by their ids, or None after the
    skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not (os.path.isfile(path) and name.lower().endswith(".zip")):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        found = {}
        with zipfile.ZipFile(path) as z:
            for info in z.infolist():
                if not info.filename.lower().endswith(".sldprt"):
                    continue
                data = z.read(info)
                part_id = content_id(data)
                if part_id in (FILLETED, SHELLED, SHEET):
                    os.makedirs(work, exist_ok=True)
                    part = os.path.join(work, f"{part_id}.sldprt")
                    with open(part, "wb") as out:
                        out.write(data)
                    found[part_id] = part
        for part_id in (FILLETED, SHELLED, SHEET):
            check(part_id in found, f"the archive {ARCHIVE} holds no part {part_id}")
        print(f"the parts {FILLETED}, {SHELLED} and {SHEET} from {FOLDER}/{name}")
        return found
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
    return None


def cli_json(arguments, what):
    done = subprocess.run(arguments, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    check(done.returncode == 0,
          f"{what} failed ({done.returncode}):\n{(done.stdout + done.stderr)[-4000:]}")
    return json.loads(done.stdout)


def built(report, what):
    """The volume of a document report's one body, every feature of its
    timeline rebuilt without an error."""
    for feature in (report.get("timeline") or {}).get("features", []):
        check(feature.get("status") != "error",
              f"{what}: {feature.get('name')} fails: {feature.get('error')}")
    bodies = report.get("bodies", [])
    check(len(bodies) == 1, f"{what}: {len(bodies)} bodies, not 1: "
                            f"{[b.get('name') for b in bodies]}")
    volume = bodies[0].get("volume")
    check(isinstance(volume, (int, float)) and volume > 0.0, f"{what}: no volume: {bodies[0]}")
    return float(volume)


def same(a, b):
    return abs(a - b) <= SAME * max(abs(a), abs(b))


def parameters_of(parameters, feature):
    """The feature's (a saved design's record) of the model parameters."""
    owners = {str(feature.get("uid")), str(feature.get("name"))}
    return [p for p in parameters if str(p.get("owner")) in owners]


def value_of(parameter, kind):
    """A parameter's value in mm or degrees, None when it is not of `kind`."""
    v = parameter.get("value")
    if not isinstance(v, (int, float)):
        return None
    unit = str(parameter.get("unit", ""))
    is_angle = unit.startswith("deg") or unit in ("rad", "°")
    if kind == "angle":
        return math.degrees(v) if is_angle else None
    return None if is_angle else float(v)


def part_case(cli, work, part, label, edits, counts, stored=None):
    imported = os.path.join(work, f"{label}.mitcad")
    report_path = os.path.join(work, f"{label}-report.json")
    done = subprocess.run([cli, "import-sldprt", part, "--check", "--save", imported,
                           "--report", report_path],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")
    output = (done.stdout or "") + (done.stderr or "")
    line = next((x.strip() for x in output.splitlines()
                 if x.strip().startswith("feature history:")), "")
    print(f"note {label}: {line}")
    check(done.returncode == 0, f"{label}: the import failed ({done.returncode}):\n{output[-4000:]}")
    with open(report_path, encoding="utf-8") as f:
        history = json.load(f).get("history", {})
    for kind, number in counts.items():
        got = history.get("counts", {}).get(kind, {})
        check(got.get("read") == number and got.get("translated") == number,
              f"{label}: the report's {kind}: {got}, not {number} read and translated:\n"
              f"{json.dumps(history.get('features'), ensure_ascii=False)[:3000]}")
    check(history.get("replayed") is True,
          f"{label}: the history is not replayed ({history.get('reason')}):\n{output[-4000:]}")

    design = load(imported)
    by_name = {f.get("name"): f for f in design.get("features", [])}
    if "shell" in counts:
        # The shell itself, its one removed face the back.
        shell = by_name.get(SHELL, {})
        check(shell.get("type") == "shell" and len(shell.get("faces", [])) == 1
              and shell["faces"][0].startswith("F2:start("),
              f"{label}: {SHELL} is no shell open at the back: {json.dumps(shell, ensure_ascii=False)}")
    if "sketched bend" in counts:
        # The sheet metal node's K-factor, which no body shows (0.5 is taken
        # where it is not read).
        rules = next((f for f in design.get("features", []) if f.get("type") == "sheet_rules"), {})
        k = (rules.get("allowance") or {}).get("k")
        check(k is not None and abs(value(design, k) - 0.78) < 1e-9,
              f"{label}: the sheet's K-factor is {k}, not 0.78")
    # The parameter of each edit, from one query of the design as imported.
    _, answer = run(cli, work, f"{label}-parameters", imported, [], query={"query": "parameters"})
    parameters = answer.get("parameters", answer) if isinstance(answer, dict) else answer
    changes = []  # (the edit's label, [(the parameter's name, the value set)])
    for k, (name, kind, before, after) in enumerate(edits):
        feature = by_name.get(name)
        check(feature is not None, f"{label}: no feature {name}: {sorted(by_name)}")
        rows = parameters_of(parameters, feature)
        mine = [p for p in rows if value_of(p, kind) is not None
                and abs(abs(value_of(p, kind)) - before) < 1e-6]
        check(len(mine) == 1, f"{label}: {name} has {len(mine)} {kind} parameters of {before}: "
                              f"{json.dumps(rows, ensure_ascii=False)[:2000]}")
        # A fold's angle is signed by the side of the sheet it turns towards.
        sign = "-" if value_of(mine[0], kind) < 0.0 else ""
        unit = "deg" if kind == "angle" else "mm"
        changes.append((f"{label}-edit-{k}", [(mine[0]["name"], f"{sign}{after} {unit}")]))

    # Every edit in one opening, each undone before the next.
    folder = os.path.join(work, label)
    os.makedirs(folder, exist_ok=True)
    ran, why = run_changes(cli, folder, imported, changes)
    check(ran is not None, f"{label}: {why}")
    opened, reports, back = ran
    base = built(opened, f"{label} as imported")
    print(f"note {label} as imported: {base:.3f} mm3")
    check(stored is None or same(base, stored),
          f"{label}: {base:.6f} mm3 as imported, the file's body has {stored}")
    volumes = {}
    for (case, sets), (name, _, before, _) in zip(changes, edits):
        got = volumes[case] = built(reports[case], case)
        check(not same(got, base), f"{case}: {name} {before} -> {sets[0][1]} leaves the "
                                   f"volume at {got:.3f} mm3")
        print(f"ok   {label}: {name} {before} -> {sets[0][1]}: {got:.3f} mm3")
    # The last edit undone too: the shape as imported.
    undone = built(back, f"{label} with its edits undone")
    check(same(undone, base), f"{label}: with its edits undone {undone:.3f} mm3, "
                              f"imported {base:.3f}")

    # The first edit saved and opened again: the same.
    case, sets = changes[0]
    edited = os.path.join(work, f"{case}.mitcad")
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"cmd": "set_parameter", "name": name, "expression": value}
                   for name, value in sets], f)
    got = built(cli_json([cli, "run", script, "--open", imported, "--save", edited, "--json"],
                         f"{case} saved"), f"{case} saved")
    check(same(got, volumes[case]), f"{case}: saved {got:.3f} mm3, {volumes[case]:.3f} in the "
                                    f"opening of every edit")
    reopened = built(cli_json([cli, "info", edited, "--json"], f"{case} reopened"),
                     f"{case} reopened")
    check(same(reopened, got), f"{case}: reopened {reopened:.3f} mm3, saved {got:.3f}")
    print(f"ok   {label}: edits undone {undone:.3f} mm3; {case} saved and reopened "
          f"{reopened:.3f} mm3")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    parts = find_parts(work)
    if parts is None:
        return 0
    blends = {"sketch": 3, "extrude": 3, "fillet": 2, "chamfer": 1}
    part_case(options.cli, work, parts[FILLETED], "filleted", EDITS, blends)
    part_case(options.cli, work, parts[SHELLED], "shelled", SHELL_EDITS, dict(blends, shell=1),
              SHELLED_VOLUME)
    # (mitcad#6212) The sheet metal part: a plate and a fold along its line.
    sheet = {"sketch": 2, "sheet metal": 1, "sketched bend": 1}
    part_case(options.cli, work, parts[SHEET], "sheet", SHEET_EDITS, sheet)
    print("sldprt history older blends: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
