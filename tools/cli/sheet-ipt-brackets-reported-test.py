# SPDX-License-Identifier: MIT
"""The reported `.ipt` sheet-metal brackets with their history (mitcad#3407,
mitcad#3520, mitcad#3560, cloud report #1153; never committed).

The reports' archives are under MITCAD_MITCAD_REPORTED: the first bracket's
in `github-824/`, the two later ones' in `cloud-1153/`, each found by its
content id (the first 8 hex digits of its SHA-256), each part in it by its
own, copied into the work folder. Under the test runner that is the folder it
made for this test alone (TMPDIR, `mitcad-test-...`: on the machine it runs on,
removed after it), else `--work`. That one is in the build folder, which a
check node reaches over the network: in a pause of the file server the test
took 25 s instead of 6 s with the same 10 s of processor time (mitcad#7546).
Three brackets of one author:

- bracket-01, 1.6 mm sheet (t 1.6, r 1.6, K 0.47): a channel of two flanges
  with corner rounds, a corner chamfer on the far corner of its second
  flange and cuts, among them a round notch whose two corners are rounded;
- bracket-02, the same channel with a third flange on the base's end;
- bracket-03, 2.5 mm sheet (t 2.5, r 2.5, K 0.47): a tray of a flange on the
  four edges of a 100 x 100 face whose corners keep a gap of their own
  (Diagonal corners, mitcad#3520), and a lip flange on the walls' top
  edges.

Each is imported with its history (`mitcad-cli import-ipt`): every
sheet-metal item must come in as a sheet feature (parametric), but those
of `KNOWN_LEFT`, which fall back to the file's stored body for the reason
named there (a known item that comes in fails the test, so that the list
shrinks with the fixes). A bracket with no item left has one body whose
Flat Pattern is valid with no reason. A failure lists each sheet-metal item
with its outcome and the import's note. Skipped when the folders or the
archives are not there.

  python3 sheet-ipt-brackets-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import zipfile

import test_time_scale

# Each archive: its folder, content id and its parts by their content ids.
ARCHIVES = [
    ("github-824", "bcbb844c", {"6abf7303": "bracket-01"}),
    ("cloud-1153", "8683b351", {"ab9a2f3f": "bracket-02", "fc46bf20": "bracket-03"}),
]
# Sheet-metal items that still fall back, with why: none since mitcad#3560
# (bracket-02's Flange5 takes the bend relief beside its bend's end where
# the base's corner round goes on past its edge; bracket-03's lips at their
# Diagonal corners across the walls' gaps are cut on the bisecting plane and
# their bends end where each angle's cross-section clears it).
KNOWN_LEFT = {}
SKIP = "sheet ipt brackets reported: skipped"
TIMEOUT = test_time_scale.limit(1800)


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def fail(message):
    sys.exit(f"FAIL: {message}")


def work_folder(work):
    """The folder the test runner made for this test, or `work` without it."""
    own = os.path.normpath(os.environ.get("TMPDIR") or ".")
    if os.path.basename(own).startswith("mitcad-test-") and os.path.isdir(own):
        return os.path.join(own, "sheet-ipt-brackets-reported")
    return work


def find_parts(work):
    """The parts copied into `work` from the reporters' archives, or None."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    if not reported:
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED is not set)")
        return None
    found = {}
    for folder, archive_id, parts in ARCHIVES:
        path = os.path.join(reported, folder)
        archive = None
        if os.path.isdir(path):
            for name in sorted(os.listdir(path)):
                full = os.path.join(path, name)
                if name.endswith(".zip") and os.path.isfile(full):
                    with open(full, "rb") as f:
                        if content_id(f.read()) == archive_id:
                            archive = full
                            break
        if archive is None:
            print(f"{SKIP} (no archive {archive_id} in MITCAD_MITCAD_REPORTED/{folder})")
            return None
        with zipfile.ZipFile(archive) as z:
            for entry in z.infolist():
                if not entry.filename.lower().endswith(".ipt"):
                    continue
                data = z.read(entry)
                tag = parts.get(content_id(data))
                if tag:
                    os.makedirs(work, exist_ok=True)
                    part = os.path.join(work, f"{tag}.ipt")
                    with open(part, "wb") as out:
                        out.write(data)
                    found[tag] = part
        missing = sorted(set(parts.values()) - set(found))
        if missing:
            fail(f"the archive {archive_id} holds no {missing}")
    return found


def cli(args, what, check=True):
    result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT)
    if check and result.returncode != 0:
        fail(f"{what} failed ({result.returncode}):\n{result.stdout[-4000:]}{result.stderr[-4000:]}")
    return result


def report_items(report):
    """The import report's timeline items (its design's)."""
    with open(report, encoding="utf-8") as f:
        data = json.load(f)
    design = data.get("design")
    if isinstance(design, dict) and isinstance(design.get("items"), list):
        return design["items"]
    fail(f"the import report {report} has no design items: keys {sorted(data)}")
    return []


def bracket(options, tag, part):
    design = os.path.join(options.work, f"{tag}.mitcad")
    report = os.path.join(options.work, f"{tag}-report.json")
    cli([options.cli, "import-ipt", part, "--save", design, "--report", report],
        f"the import of {tag}")
    items = report_items(report)
    sheet = [i for i in items if i.get("type", "").startswith("SheetMetal")]
    if not sheet:
        return [f"{tag}: the import gave no sheet-metal items"]
    listed = "\n".join(f"  {i['index']} {i['name']} ({i['type']}): {i['outcome']}"
                       f"{': ' + i['note'] if i.get('note') else ''}" for i in sheet)
    print(f"{tag}: the sheet-metal items\n{listed}")
    known = KNOWN_LEFT.get(tag, set())
    problems = []
    fell = [i["name"] for i in sheet if i["outcome"] != "parametric" and i["name"] not in known]
    if fell:
        problems.append(f"not rebuilt as sheet features: {', '.join(fell)}")
    came = [i["name"] for i in sheet if i["outcome"] == "parametric" and i["name"] in known]
    if came:
        problems.append(f"now rebuilt (take them out of KNOWN_LEFT): {', '.join(came)}")
    missing = sorted(known - {i["name"] for i in sheet})
    if missing:
        problems.append(f"no such sheet-metal items: {', '.join(missing)}")
    if problems:
        return [f"{tag}: " + "; ".join(problems)]
    if known:
        print(f"ok   {tag}: every sheet-metal item a sheet feature but {sorted(known)}")
        return []

    bodies = []
    names = cli([options.cli, "info", design, "--names"], f"info {tag}").stdout
    for line in names.splitlines():
        if line.startswith("Faces of ") and ": " in line:
            bodies.append(line[len("Faces of "):].split(": ", 1)[0])
    if len(bodies) != 1:
        return [f"{tag}: {len(bodies)} bodies, not the bracket alone: {bodies}"]
    body = bodies[0]
    steps = [{"cmd": "set_flat_pattern", "body": body},
             {"expect": {"query": {"query": "flat_pattern", "body": body},
                         "result": {"status": "valid", "diagnostics": []}}}]
    script = os.path.join(options.work, f"{tag}-flat.json")
    with open(script, "w", encoding="utf-8") as out:
        json.dump(steps, out, indent=1)
    flat = cli([options.cli, "run", script, "--open", design], f"the Flat Pattern of {tag}",
               check=False)
    if flat.returncode != 0:
        return [f"{tag}: its Flat Pattern is not valid: {(flat.stdout + flat.stderr)[-3000:]}"]
    print(f"ok   {tag}: every sheet-metal item a sheet feature, the Flat Pattern valid")
    return []


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    options.work = work_folder(options.work)
    parts = find_parts(options.work)
    if parts is None:
        return 0
    # Every bracket, so that one failure does not hide another's.
    problems = []
    for tag in sorted(parts):
        problems += bracket(options, tag, parts[tag])
    if problems:
        fail("\n".join(problems))
    return 0


if __name__ == "__main__":
    sys.exit(main())
