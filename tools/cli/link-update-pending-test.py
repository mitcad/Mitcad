# SPDX-License-Identifier: MIT
"""A design opened with its links as saved (mitcad#4331, GitHub
mitcad/Mitcad#1500), the common case: the changed linked file beside the
design, everything made by `mitcad-cli run` in the work folder (no file of
the report is used).

The report's five commands: a 30 x 20 x 10 mm box saved as `part.mitcad`,
an assembly `asm.mitcad` linking it, the box made 25 mm high and saved over
`part.mitcad`; then `run empty.json --open asm.mitcad --query ...` with
`link_update_preview` and with `links`. With `--keep-links` the preview
lists the linked component in `updated` (C1), `links` says
`"changed": true`, no line says the component is updated from its file,
and `asm.mitcad` is untouched. Without it the opening takes the changed
file as before (the preview lists nothing, the warning is printed), and
`info` does the same with and without the flag.

A face that is gone: a box with a hole (a cylinder cut) linked into an
assembly, a pin joined rigidly onto the hole's round face; the hole then
taken out of the linked file. With `--keep-links` the preview lists the
joint in `broken`, and `update_link` with `"hold_if_breaking": true`
holds: `--answers` shows the comment step's null and the update's
`"held": true` with the joint in `broken`, the design saved with `--save`
is the one opened and the opened file is untouched.

A linked file renamed outside MitCad (mitcad#7826): the same assembly with
a component pattern of the linked part and a sketch that projects its hole.
`missing_links` names the part; `set_link_path` with the file under its new
name changes the link's path and nothing else of the design, and one undo
gives the old path back. Given a box without the hole, it holds as
`update_link` does, the design unchanged.

  python3 link-update-pending-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import shutil
import subprocess
import sys

import test_time_scale

TIMEOUT = test_time_scale.limit(300)
UPDATED = "is updated from"


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def write(path, value):
    with open(path, "w", encoding="utf-8") as f:
        json.dump(value, f, indent=1)


def read(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def raw(path):
    with open(path, "rb") as f:
        return f.read()


class Folder:
    """mitcad-cli run in one folder, with the paths relative to it as the
    report gives them."""

    def __init__(self, cli, folder):
        self.cli = cli
        self.folder = folder
        os.makedirs(folder)

    def path(self, name):
        return os.path.join(self.folder, name)

    def call(self, args, what):
        result = subprocess.run([self.cli] + args, cwd=self.folder, capture_output=True,
                                text=True, timeout=TIMEOUT, check=False)
        check(result.returncode == 0,
              f"{what} ({result.returncode}):\n{result.stdout}{result.stderr}")
        return result.stdout + result.stderr

    def script(self, name, steps):
        write(self.path(name), steps)
        return name

    def query(self, name, request, opened, keep=False):
        """The answer of `request` asked after an empty script on `opened`,
        and what the run printed."""
        empty = self.script("empty.json", [])
        asked = self.script(f"{name}.json", request)
        args = ["run", empty, "--open", opened, "--query", asked, f"{name}-answer.json"]
        if keep:
            args.append("--keep-links")
        out = self.call(args, f"{name}{' --keep-links' if keep else ''}")
        return read(self.path(f"{name}-answer.json")), out


def box(height, hole=False):
    steps = [{"cmd": "add_feature", "uid": "F1",
              "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 30, "width": 20,
                      "height": height, "symmetric": False, "operation": "new_body",
                      "participants": []}}]
    if hole:
        steps.append({"cmd": "add_feature", "uid": "F2",
                      "def": {"type": "cylinder", "plane": "xy", "center": [15, 10],
                              "diameter": 6, "height": height, "operation": "cut",
                              "participants": ["F1.b0"]}})
    return steps


def taller_box(cli, work):
    """The report's case: the linked box made taller."""
    here = Folder(cli, os.path.join(work, "taller"))
    here.call(["run", here.script("part_a.json", box(10)), "--save", "part.mitcad"], "part_a")
    here.call(["run", here.script("asm.json", [{"cmd": "insert_component",
                                                "path": "part.mitcad", "name": "Part"}]),
               "--save", "asm.mitcad"], "asm")
    here.call(["run", here.script("part_b.json", box(25)), "--save", "part.mitcad"], "part_b")
    saved = raw(here.path("asm.mitcad"))

    preview, out = here.query("preview", {"query": "link_update_preview"}, "asm.mitcad", keep=True)
    check(preview.get("updated") == ["C1"],
          f"--keep-links: the preview does not list the changed component: {preview}")
    check(UPDATED not in out, f"--keep-links: the opening updated the link:\n{out}")
    links, out = here.query("links", {"query": "links"}, "asm.mitcad", keep=True)
    rows = links.get("links") or []
    check(len(rows) == 1 and rows[0].get("changed") is True and rows[0].get("component") == "C1",
          f"--keep-links: the links query does not say the file changed: {links}")
    check(UPDATED not in out, f"--keep-links: the opening updated the link:\n{out}")
    check(raw(here.path("asm.mitcad")) == saved, "--keep-links: asm.mitcad changed")
    print("ok   --keep-links: the preview lists C1, links says changed, no update warning")

    # The default opening takes the changed file, as the application's does.
    preview, out = here.query("preview", {"query": "link_update_preview"}, "asm.mitcad")
    check(preview.get("updated") == [] and UPDATED in out,
          f"the default opening does not take the changed file: {preview}\n{out}")
    out = here.call(["info", "asm.mitcad"], "info")
    check(UPDATED in out, f"info does not take the changed file:\n{out}")
    out = here.call(["info", "asm.mitcad", "--keep-links"], "info --keep-links")
    check(UPDATED not in out, f"info --keep-links updated the link:\n{out}")
    check(raw(here.path("asm.mitcad")) == saved, "opening asm.mitcad changed it")
    print("ok   without the flag the opening follows the link; info --keep-links does not")


def hole_face(here, feature):
    """The name of the linked hole's round face in the assembly."""
    faces, _ = here.query("faces", {"query": "faces", "body": f"{feature}.b0", "geometry": True},
                          "asm.mitcad")
    if isinstance(faces, dict):
        faces = faces.get("faces", [])
    prefix = f"{feature}:import("
    found = [name for face in faces if face.get("surface") == "cylinder"
             for name in face.get("names", []) if name.startswith(prefix)]
    check(len(found) >= 1, f"no round face of the linked hole among {faces}")
    return found[0]


def comparable(design):
    """What a held update leaves as it was."""
    return {key: design.get(key) for key in ("features", "components", "occurrences",
                                             "parameters")}


def pinned_hole(cli, folder):
    """A linked part with a hole (`part.mitcad`) and a pin joined into it, in
    `joined.mitcad`; also the uid of the link's feature and the hole's face."""
    here = Folder(cli, folder)
    here.call(["run", here.script("holed.json", box(10, hole=True)), "--save", "part.mitcad"],
              "holed part")
    here.call(["run", here.script("asm.json", [
        {"cmd": "insert_component", "path": "part.mitcad", "name": "Part"},
        {"cmd": "ground_occurrence", "occurrence": "Part:1"},
        {"cmd": "activate_component", "component": "Root"},
        {"cmd": "create_component", "name": "Pin", "transform": {"translation": [0, 0, 100]}},
        {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
                                       "diameter": 4, "height": 8, "operation": "new_body"}},
        {"cmd": "activate_component", "component": "Root"},
    ]), "--save", "asm.mitcad"], "asm")
    design = read(here.path("asm.mitcad"))
    feature = next((c["link"]["feature"] for c in design.get("components", [])
                    if c.get("name") == "Part" and isinstance(c.get("link"), dict)), None)
    pin = next((f["uid"] for f in design.get("features", []) if f.get("type") == "cylinder"), None)
    check(feature is not None and pin is not None,
          f"asm.mitcad: no linked Part ({feature}) or pin ({pin})")
    hole = hole_face(here, feature)
    here.call(["run", here.script("join.json", [
        {"cmd": "add_joint", "kind": "rigid", "flip": True, "name": "OnPin",
         "a": {"occurrence": "Pin:1", "geometry": {"body": f"{pin}.b0", "face": f"{pin}:bottom"}},
         "b": {"occurrence": "Part:1", "geometry": {"body": f"{feature}.b0", "face": hole}}},
        {"expect": {"query": {"query": "joints"},
                    "result": {"joints": [{"name": "OnPin", "state": "placed", "solved": True}]}}},
    ]), "--open", "asm.mitcad", "--save", "joined.mitcad"], "join")
    return here, feature, hole


def lost_hole(cli, work):
    """A joint on a linked hole that the file no longer has."""
    here, _, _ = pinned_hole(cli, os.path.join(work, "hole"))
    # The hole taken out of the linked file.
    here.call(["run", here.script("plain.json", box(10)), "--save", "part.mitcad"], "plain part")
    saved = raw(here.path("joined.mitcad"))

    preview, out = here.query("preview", {"query": "link_update_preview", "component": "Part"},
                              "joined.mitcad", keep=True)
    broken = preview.get("broken") or []
    check(preview.get("updated") == ["C1"]
          and any(b.get("kind") == "joint" and b.get("name") == "OnPin" for b in broken),
          f"--keep-links: the preview does not list the joint on the lost hole: {preview}")
    check(UPDATED not in out, f"--keep-links: the opening updated the link:\n{out}")
    print("ok   --keep-links: the preview lists the joint on the lost hole in broken")

    hold = here.script("hold.json", [
        {"comment": "Update Link held when it would leave items broken"},
        {"cmd": "update_link", "component": "Part", "hold_if_breaking": True},
    ])
    out = here.call(["run", hold, "--open", "joined.mitcad", "--keep-links",
                     "--answers", "answers.json", "--save", "held.mitcad"], "hold")
    check(UPDATED not in out, f"--keep-links: the opening updated the link:\n{out}")
    answers = read(here.path("answers.json"))
    check(isinstance(answers, list) and len(answers) == 2 and answers[0] is None,
          f"--answers: not one answer per step: {answers}")
    held = answers[1]
    check(held.get("held") is True
          and any(b.get("kind") == "joint" and b.get("name") == "OnPin"
                  for b in held.get("broken") or []),
          f"update_link did not hold with the joint broken: {held}")
    check(comparable(read(here.path("held.mitcad"))) == comparable(read(here.path("joined.mitcad"))),
          "the held update changed the design")
    check(raw(here.path("joined.mitcad")) == saved, "joined.mitcad changed")
    print("ok   update_link held: --answers shows held and the joint, the design unchanged")


def link_paths(design):
    return {c["uid"]: c["link"]["path"] for c in design.get("components", [])
            if isinstance(c.get("link"), dict)}


def renamed_file(cli, work):
    """The linked file renamed outside MitCad, and given back to its link."""
    here, feature, hole = pinned_hole(cli, os.path.join(work, "renamed"))
    part = next(o["uid"] for o in read(here.path("joined.mitcad"))["occurrences"]
                if o.get("component") == "C1")
    here.call(["run", here.script("use.json", [
        {"cmd": "add_feature", "def": {"type": "rectangular_pattern",
                                       "objects": {"type": "components", "occurrences": [part]},
                                       "direction1": {"axis": "x", "quantity": 3, "distance": 200},
                                       "distance_type": "extent"}},
        {"cmd": "sketch.create"},
    ]), "--open", "joined.mitcad", "--answers", "use-answers.json", "--save", "used.mitcad"],
        "pattern and sketch")
    sketch = read(here.path("use-answers.json"))[1]["uid"]
    here.call(["run", here.script("project.json", [
        {"cmd": "sketch.project", "sketch": sketch, "source": hole, "body": f"{feature}.b0",
         "occurrence": part, "linked": True},
    ]), "--open", "used.mitcad", "--save", "used.mitcad"], "projection")
    os.makedirs(here.path("stock"))
    os.rename(here.path("part.mitcad"), here.path("stock/bolt.mitcad"))
    used = read(here.path("used.mitcad"))
    check(link_paths(used) == {"C1": "part.mitcad"}, f"the link: {link_paths(used)}")

    missing, _ = here.query("missing", {"query": "missing_links"}, "used.mitcad", keep=True)
    check([(l["component"], l["path"]) for l in missing["links"]] == [("C1", "part.mitcad")],
          f"the renamed file is not listed as missing: {missing}")

    def give(name, path, more=(), **options):
        """set_link_path's answer, and the design saved after it."""
        step = {"cmd": "set_link_path", "component": "C1", "path": path,
                "design": here.path("used.mitcad"), "hold_if_breaking": True}
        here.call(["run", here.script(f"{name}.json", [step, *more]), "--open", "used.mitcad",
                   "--keep-links", "--answers", f"{name}-answers.json",
                   "--save", f"{name}.mitcad"], name)
        return read(here.path(f"{name}-answers.json"))[0], read(here.path(f"{name}.mitcad"))

    answer, found = give("found", "stock/bolt.mitcad", [
        {"expect": {"query": {"query": "joints"},
                    "result": {"joints": [{"name": "OnPin", "state": "placed", "solved": True}]}}}])
    check(answer["updated"] == [] and answer["held"] is False and answer["broken"] == [],
          f"set_link_path of the same design: {answer}")
    check(link_paths(found) == {"C1": "stock/bolt.mitcad"}, f"the new path: {link_paths(found)}")
    for component in found["components"]:
        if component["uid"] == "C1":
            component["link"]["path"] = "part.mitcad"
    check(comparable(found) == comparable(used),
          "set_link_path changed more of the design than the link's path")
    left, _ = here.query("left", {"query": "missing_links"}, "found.mitcad", keep=True)
    check(left["links"] == [], f"still missing: {left}")
    _, undone = give("undone", "stock/bolt.mitcad", [{"cmd": "undo"}])
    check(comparable(undone) == comparable(used), "one undo does not give the old link back")
    print("ok   a renamed file's link takes the new path; joint, pattern and projection stay")

    here.call(["run", here.script("plain.json", box(10)), "--save", "stock/plain.mitcad"], "plain")
    answer, held = give("held", "stock/plain.mitcad")
    check(answer["held"] is True and any(b.get("name") == "OnPin" for b in answer["broken"]),
          f"set_link_path of another design did not hold: {answer}")
    check(comparable(held) == comparable(used), "the held set_link_path changed the design")
    print("ok   another design that breaks the joint is held, the design unchanged")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    cli = os.path.abspath(args.cli)
    taller_box(cli, work)
    lost_hole(cli, work)
    renamed_file(cli, work)
    return 0


if __name__ == "__main__":
    sys.exit(main())
