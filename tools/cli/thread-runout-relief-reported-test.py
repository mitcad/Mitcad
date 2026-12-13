# SPDX-License-Identifier: MIT
"""A modelled thread's run-out past a relief groove (mitcad#4528, GitHub
#1581), the reporter's scripts by mitcad-cli run on a new document with the
real kernel.

- The bore: a cylinder Ø90 x 20, a Ø66.376 bore cut from its bottom to
  z = 7.5, a Ø68.4 relief cut below the floor, M68x1.5 6H modelled in the
  bore. Reported: with a relief 0.3, 0.6 and 0.9 pitches wide the thread's
  faces reached z = 8.55, 8.10 and 7.65, past the floor; 0.6 pitches with
  `ends: "flat"` the same. Checked: with reliefs of 0.1, 0.2, 0.3, 0.6, 0.9
  and 1.1 pitches and both `ends` values, the thread builds (status ok),
  its faces (named F4:thread(...)) reach z = 7.5 at most, and the highest
  is the bore's end, 7.5 less the relief (the reported 7.35, 7.20 and 5.85
  of 0.1, 0.2 and 1.1 pitches as before).
- The shaft: a Ø20 shoulder up to z = 10, a Ø7.8 relief and a Ø10 shaft
  above it, M10x1.5 6g modelled on the shaft. Reported: with a relief of
  0.6 pitches the thread's faces reached down to z = 9.4, into the
  shoulder. Checked: with reliefs of 0.2, 0.6 and 1.1 pitches and both
  `ends` values, its faces reach down to the shaft's end at most, never
  below z = 10.

  python3 thread-runout-relief-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import subprocess
import sys

PITCH = 1.5
FLOOR = 7.5
SHOULDER = 10.0
# The thread's faces' ends against the expected (mm).
SAME = 1e-3


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def check(condition, message):
    if not condition:
        fail(message)


def run(cli, work, case, steps, query):
    """mitcad-cli run of `steps` on a new document; the answer of `query`."""
    script = os.path.join(work, f"{case}-script.json")
    asked = os.path.join(work, f"{case}-query.json")
    answer = os.path.join(work, f"{case}-answer.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#4528: {case}."}] + steps, f, indent=1)
    with open(asked, "w", encoding="utf-8") as f:
        json.dump(query, f)
    done = subprocess.run([cli, "run", script, "--query", asked, answer], capture_output=True, text=True,
                          encoding="utf-8", errors="replace")
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    with open(answer, encoding="utf-8") as f:
        return json.load(f)


def cylinder(z, diameter, height, operation):
    plane = "xy" if z == 0 else {"origin": [0, 0, z], "normal": [0, 0, 1]}
    feature = {"type": "cylinder", "plane": plane, "center": [0, 0], "diameter": diameter, "height": height,
               "operation": operation}
    if operation != "new_body":
        feature["participants"] = ["F1.b0"]
    return {"cmd": "add_feature", "def": feature}


def thread_faces(case, answer):
    """The z ranges (low, high) of the thread's faces."""
    check(isinstance(answer, list), f"{case}: the faces query answered {str(answer)[:400]}")
    ranges = []
    for face in answer:
        if any(name.startswith("F4:thread(") for name in face.get("names", [])) and face.get("bbox"):
            ranges.append((face["bbox"]["min"][2], face["bbox"]["max"][2]))
    check(ranges, f"{case}: no face of the thread")
    return ranges


def bore(cli, work, widths, ends):
    case = f"bore-{widths}P-{ends}"
    width = widths * PITCH
    end = FLOOR - width
    steps = [cylinder(0, 90, 20, "new_body"),
             cylinder(0, 66.376, FLOOR, "cut"),
             cylinder(FLOOR, 68.4, -width, "cut"),
             {"cmd": "add_feature", "def": {
                 "type": "thread", "faces": [{"body": "F1.b0", "face": "F2:side0"}],
                 "thread": {"designation": "M68x1.5", "class": "6H"}, "modeled": True, "ends": ends}},
             {"expect": {"feature": "F4", "status": "ok"}}]
    ranges = thread_faces(case, run(cli, work, case, steps, {"query": "faces", "body": "F1.b0", "geometry": True}))
    high = max(r[1] for r in ranges)
    print(f"{case}: the thread's faces reach z = {high:.4f} (the floor at {FLOOR}, the bore's end at {end:.4f})")
    check(high <= FLOOR + SAME, f"{case}: the thread cuts into the floor up to z = {high}")
    check(abs(high - end) <= SAME, f"{case}: the thread's faces end at z = {high}, not at the bore's end {end}")


def shaft(cli, work, widths, ends):
    case = f"shaft-{widths}P-{ends}"
    width = widths * PITCH
    end = SHOULDER + width
    steps = [cylinder(0, 20, SHOULDER, "new_body"),
             cylinder(SHOULDER, 7.8, 20, "join"),
             cylinder(end, 10, 30 - end, "join"),
             {"cmd": "add_feature", "def": {
                 "type": "thread", "faces": [{"body": "F1.b0", "face": "F3:side0"}],
                 "thread": {"designation": "M10x1.5", "class": "6g"}, "modeled": True, "ends": ends}},
             {"expect": {"feature": "F4", "status": "ok"}}]
    ranges = thread_faces(case, run(cli, work, case, steps, {"query": "faces", "body": "F1.b0", "geometry": True}))
    low = min(r[0] for r in ranges)
    print(f"{case}: the thread's faces reach down to z = {low:.4f} (the shoulder at {SHOULDER}, "
          f"the shaft's end at {end:.4f})")
    check(low >= SHOULDER - SAME, f"{case}: the thread cuts into the shoulder down to z = {low}")
    check(abs(low - end) <= SAME, f"{case}: the thread's faces end at z = {low}, not at the shaft's end {end}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    for ends in ("run_out", "flat"):
        for widths in (0.1, 0.2, 0.3, 0.6, 0.9, 1.1):
            bore(options.cli, work, widths, ends)
        for widths in (0.2, 0.6, 1.1):
            shaft(options.cli, work, widths, ends)
    print("thread runout relief reported: all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
