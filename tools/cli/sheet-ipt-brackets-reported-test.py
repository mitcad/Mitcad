# SPDX-License-Identifier: MIT
"""The reported `.ipt` sheet-metal brackets with their history (mitcad#3407,
cloud report #1153; never committed): each opens with a usable Flat Pattern.

The report's archive is in `cloud-1153/` under MITCAD_MITCAD_REPORTED,
found by its content id (the first 8 hex digits of its SHA-256), each part
in it by its own, copied into the work folder. Two sheet-metal brackets
of one author: the first of 1.6 mm sheet (rules t 1.6, r 1.6, K 0.47),
where the report's Flat Pattern named its fifth flange; the second of
2.5 mm sheet (t 2.5, r 2.5, K 0.47), where it named its third flange,
the sheet before it re-derived as a 90 x 90 face (20250 mm3, 17100 mm2)
and the file's body after it 44631.709 mm3 and 37181.238 mm2.

Each is imported with its history (`mitcad-cli import-ipt`): every
sheet-metal item of the report must come in as a sheet feature (parametric
or partial, no fallback to the file's stored body), and the one body's Flat
Pattern must be valid with no reason. A failure lists each sheet-metal item
with its outcome and the import's note, and the Flat Pattern's reason, so
that the check's log shows where the replay leaves the file. Skipped when
the folder or the archive is not there.

  python3 sheet-ipt-brackets-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import zipfile

ARCHIVE = "8683b351"  # the reporter's archive
PARTS = {"ab9a2f3f": "bracket-a", "fc46bf20": "bracket-b"}  # its two parts
FOLDER = "cloud-1153"
SKIP = "sheet ipt brackets reported: skipped"
TIMEOUT = 1800


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def fail(message):
    sys.exit(f"FAIL: {message}")


def find_parts(work):
    """The parts copied into `work` from the reporter's archive, or None."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not (name.endswith(".zip") and os.path.isfile(path)):
            continue
        with open(path, "rb") as f:
            if content_id(f.read()) != ARCHIVE:
                continue
        found = {}
        with zipfile.ZipFile(path) as archive:
            for entry in archive.infolist():
                if not entry.filename.lower().endswith(".ipt"):
                    continue
                data = archive.read(entry)
                tag = PARTS.get(content_id(data))
                if tag:
                    os.makedirs(work, exist_ok=True)
                    part = os.path.join(work, f"{tag}.ipt")
                    with open(part, "wb") as out:
                        out.write(data)
                    found[tag] = part
        if len(found) != len(PARTS):
            fail(f"the archive {ARCHIVE} holds {sorted(found)}, not {sorted(PARTS.values())}")
        return found
    print(f"{SKIP} (no archive {ARCHIVE} in {folder})")
    return None


def cli(args, what, check=True):
    result = subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT)
    if check and result.returncode != 0:
        fail(f"{what} failed ({result.returncode}):\n{result.stdout[-4000:]}{result.stderr[-4000:]}")
    return result


def bracket(options, tag, part):
    design = os.path.join(options.work, f"{tag}.mitcad")
    report = os.path.join(options.work, f"{tag}-report.json")
    cli([options.cli, "import-ipt", part, "--save", design, "--report", report],
        f"the import of {tag}")
    with open(report, encoding="utf-8") as f:
        items = json.load(f)["designs"][0]["items"]
    sheet = [i for i in items if i.get("type", "").startswith("SheetMetal")]
    if not sheet:
        return [f"{tag}: the import gave no sheet-metal items"]
    listed = "\n".join(f"  {i['index']} {i['name']} ({i['type']}): {i['outcome']}"
                       f"{': ' + i['note'] if i.get('note') else ''}" for i in sheet)
    print(f"{tag}: the sheet-metal items\n{listed}")
    problems = []
    fell = [i["name"] for i in sheet if i["outcome"] not in ("parametric", "partial")]
    if fell:
        problems.append(f"not rebuilt as sheet features: {', '.join(fell)}")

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
        problems.append(f"its Flat Pattern is not valid: {(flat.stdout + flat.stderr)[-3000:]}")
    if problems:
        return [f"{tag}: " + "; ".join(problems)]
    print(f"ok   {tag}: every sheet-metal item a sheet feature, the Flat Pattern valid")
    return []


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    parts = find_parts(options.work)
    if parts is None:
        return 0
    # Both brackets, so that one failure does not hide the other's.
    problems = []
    for tag in sorted(parts):
        problems += bracket(options, tag, parts[tag])
    if problems:
        fail("\n".join(problems))
    return 0


if __name__ == "__main__":
    sys.exit(main())
