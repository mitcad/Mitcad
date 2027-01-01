# SPDX-License-Identifier: MIT
"""The threads of the parts that the library generators of tools/libraries
make (mitcad#6716). Every part that has a thread in reality has a thread
feature, and its picture shows it.

From the tables and the group files alone: every fastener but the washers is
to have a thread, a nut and a rivet nut in a bore of the thread's minor
diameter, and each size of a tapping screw has a thread of its own; no part
of the profile library's group files whose name speaks of a thread is without
one or a reason; a hole that a groove runs into has its middle where the
hole's is; the pneumatic cylinders and the rod's mountings have
theirs. A part without its thread is refused, by name.

With mitcad-cli: an ISO 4032 nut's picture is made with its thread modelled
(the nut loses material between its bore and the thread's major diameter);
one whose thread is missing, and one whose thread its row leaves out, are
told as rendered without it, which ends a generator's --strict. The render
itself is replaced by a small picture: what is asked to be rendered is
checked. Then parts of a supplier's files: a slot nut of three thread sizes
whose one solid has an M5 hole, each row with its own bore and thread, and a
stud with an outside thread.

The designs go to the folder the test runner made for this test alone
(TMPDIR, `mitcad-test-...`: on the machine the test runs on, removed after
it), else to --work, and a design whose report is known is not opened again
for it (mitcad#7628).

    python3 library-threads-test.py --cli <mitcad-cli> --libraries <tools/libraries> --work <folder>
"""

import argparse
import copy
import importlib.util
import json
import math
import os
import shutil
import struct
import subprocess
import sys
import zlib

import test_time_scale

FAILURES = []
MINOR_PITCHES = 1.25 * math.sin(math.radians(60.0))


def check(condition, text):
    if not condition:
        FAILURES.append(text)


def fail(message):
    sys.exit(f"library threads: FAILED: {message}")


def load(libraries, name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), os.path.join(libraries, f"{name}.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def work_folder(work):
    """The folder the test runner made for this test, or `work` without it.
    A check node reaches the build folder over the network: with the file
    server busy, one small design took 4.5 s to change and save there."""
    own = os.path.normpath(os.environ.get("TMPDIR") or ".")
    if os.path.basename(own).startswith("mitcad-test-") and os.path.isdir(own):
        return os.path.join(own, "library-threads")
    return work


def bore_of(length, across):
    return math.pi / 4 * across ** 2 * length


# ---------------------------------------------------------------------
# From the tables and the group files

def check_fasteners(g, previews):
    items = g.standards(g.SIZES + g.INCH_SIZES + g.TAPPING_SIZES) + g.rivet_nut_items(g.SIZES)
    washers = [item["id"] for item in items if not g.is_threaded(item)]
    check(sorted(washers) == ["inch-plain-washer", "iso7089"], f"the parts without a thread: {washers}")
    inside = [item for item in items if item["profile"] in g.INSIDE]
    check([item["id"] for item in inside] == ["iso4032", "inch-hex-nut", "rivet-nut-flat", "rivet-nut-reduced"],
          f"the parts with an inside thread: {[item['id'] for item in inside]}")
    for item in inside:
        name = g.INSIDE[item["profile"]]
        commands = item["build"](item.get("expressions") or item["first"], item.get("comments"))
        bore = next(c["def"] for c in commands if c.get("name") == name)
        check(bore["diameter"] == previews.minor_diameter(), f"{item['id']}: the bore is {bore['diameter']}")
    for item in items:
        if g.is_threaded(item):
            check({"d", "P"} <= set(item["first"]), f"{item['id']}: no thread size among {list(item['first'])}")
        if item.get("sized_threads"):
            for size in {row["select"]["Size"].partition(" ")[0] for row in item["rows"]}:
                check(g.tapping_thread(size)["designation"].startswith(size), f"{item['id']}: no thread of {size}")


def check_groups(p, libraries):
    entries, _, _ = p.read_groups(os.path.join(libraries, "profiles"), [])
    check(p.unthreaded(entries) == [], f"parts without their thread: {p.unthreaded(entries)}")
    threaded = [entry for entry in entries if p.has_thread(entry)]
    print(f"group files: {len(threaded)} of {len(entries)} parts have a thread")
    check(len(threaded) > 100, f"only {len(threaded)} parts with a thread")
    nut = copy.deepcopy(next(e for e in entries if e.get("threads") and "nut" in e["name"].lower()))
    del nut["threads"]
    check(p.unthreaded([nut]) == [nut["id"]], f"{nut['id']} without its thread is not told")
    nut["no_thread"] = "a plain hole"
    check(p.unthreaded([nut]) == [], f"{nut['id']} with its reason is told")


class GroovedNut:
    """A design with a hole from y = -5.2 to 0 whose top a groove runs into:
    the middle of its face's area lies under the hole's middle."""

    def query(self, _document, query):
        if query["query"] == "bodies":
            return [{"uid": "F1.b0"}]
        return {"faces": [{"names": ["F1:f1"], "radius": 2.4585, "axis": [0.0, -1.0, 0.0], "area": 79.17,
                           "origin": [0.0, -2.63522, 9.5],
                           "bbox": {"min": [-2.4585, -5.2, 7.0415], "max": [2.4585, 0.0, 11.9585]}}]}


def check_middle(p):
    """A hole is filled and bored again where it is, not where its face's
    own point says."""
    holes = p.cylinders(GroovedNut(), None)
    check(len(holes) == 1 and holes[0]["whole"] and abs(holes[0]["length"] - 5.2) < 1e-9
          and all(abs(a - b) < 1e-9 for a, b in zip(holes[0]["middle"], (0.0, -2.6, 9.5))),
          f"the hole that a groove runs into: {holes}")


def check_scripts(scripts, previews, libraries):
    folder = os.path.join(libraries, "pneumatic-cylinders")
    with open(os.path.join(folder, "designs.json"), encoding="utf-8") as f:
        entries = json.load(f)["components"]
    threaded = [entry["id"] for entry in entries if entry.get("threaded")]
    check(len(threaded) == 5, f"the cylinders, the rod clevis and the rod eye are threaded, not {threaded}")
    for entry in entries:
        with open(os.path.join(folder, entry["script"]), encoding="utf-8") as f:
            threads = previews.thread_commands(json.load(f))
        check(bool(threads) == bool(entry.get("threaded")), f"{entry['id']}: {len(threads)} threads")
        try:
            scripts.check_threads(entry, threads)
        except scripts.DesignError as e:
            check(False, str(e))
    try:
        scripts.check_threads(dict(entries[0], threaded=True), [])
        check(False, "a threaded design without a thread is taken")
    except scripts.DesignError as e:
        check("without a thread feature" in str(e), f"the refusal: {e}")


# ---------------------------------------------------------------------
# With mitcad-cli

class Runner:
    def __init__(self, cli, work):
        self.cli, self.work = cli, work

    def call(self, arguments, what):
        result = subprocess.run([str(a) for a in arguments], capture_output=True, text=True, encoding="utf-8",
                                errors="replace", timeout=test_time_scale.limit(120))
        if result.returncode != 0:
            fail(f"{what} ({result.returncode}):\n{result.stdout[-2500:]}{result.stderr[-2500:]}")
        return result.stdout + result.stderr

    def script(self, name, steps):
        path = os.path.join(self.work, f"{name}.json")
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            json.dump(steps, f, indent=1)
        return path

    def make(self, name, commands):
        target = os.path.join(self.work, f"{name}.mitcad")
        self.call([self.cli, "run", self.script(name, commands), "--save", target], name)
        return target

    def expect(self, name, steps, design):
        """Runs steps with expectations on a design; nothing is saved."""
        self.call([self.cli, "run", self.script(name, steps), "--open", design], name)


def small_picture():
    """An 8 x 8 RGBA picture, all covered."""
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)
    rows = b"".join(b"\0" + bytes([120, 130, 140, 255]) * 8 for _ in range(8))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 8, 8, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def check_pictures(run, g, previews):
    """The nut's picture with its thread modelled, and those that are told."""
    item = next(i for i in g.standards(["M5"]) if i["id"] == "iso4032")
    commands = item["build"](item["first"], item.get("comments"))
    design = run.make("nut", commands)
    # One look at the design and one run that changes it (mitcad#7010): what
    # the changed design holds is the run's own report, not another opening,
    # and says what an opening of the saved file does.
    real, started = previews.run, []

    def counted(command, timeout=600):
        started.append(command[1])
        return real(command, timeout)

    previews.run = counted
    try:
        threads = g.more_threads(run.cli, item, commands, design, run.work, [])
        kept = previews.design_report(run.cli, design)
    finally:
        previews.run = real
    check(started == ["info", "run"], f"the nut's thread took the mitcad-cli runs {started}, not info and run")
    opened = json.loads(run.call([run.cli, "info", design, "--json"], "the nut's report"))
    for what, report in (("the run", kept), ("the saved file", opened)):
        check([b["uid"] for b in report["bodies"]] == ["F2.b0"], f"the bodies of {what}: {report['bodies']}")
    check(abs(kept["bodies"][0]["volume"] - opened["bodies"][0]["volume"]) < 1e-6,
          f"the nut has {kept['bodies'][0]['volume']} mm3 in the run, {opened['bodies'][0]['volume']} in its file")
    check([t["name"] for t in threads] == ["Thread"] and not previews.PROBLEMS, f"the nut's threads {threads}")
    d, pitch, across, height = (item["first"][n] for n in ("d", "P", "s", "mn"))
    prism = math.sqrt(3) / 2 * across ** 2 * height
    bored = prism - bore_of(height, d - MINOR_PITCHES * pitch)
    volume = previews.design_bodies(run.cli, design)[0]["volume"]
    check(abs(volume - bored) < 1e-3, f"the nut's volume {volume}, not {bored}")

    staged = []

    def rendered(command, timeout=600):
        if command[1] != "render":
            return real(command, timeout)
        staged.append(previews.design_bodies(run.cli, command[2])[0]["volume"])
        with open(command[command.index("-o") + 1], "wb") as f:
            f.write(small_picture())
        return subprocess.CompletedProcess(command, 0, "", "")

    # Made by run_commands, which keeps each one's report for its picture.
    left_out, plain = (os.path.join(run.work, f"nut-{what}.mitcad") for what in ("left-out", "plain"))
    thread = next(f["uid"] for f in previews.design_features(run.cli, design) if f.get("name") == "Thread")
    previews.run_commands(run.cli, [{"cmd": "suppress_feature", "suppressed": True, "uid": thread}], left_out,
                          run.work, name="nut-left-out", design=design)
    previews.run_commands(run.cli, commands, plain, run.work, name="nut-plain")
    previews.run = rendered
    try:
        for what, source, wanted in (
                ("the nut", design, "rendered"),
                ("a nut without its thread", plain,
                 "rendered without its thread (Thread: no such thread in the design)"),
                ("a nut whose thread is left out", left_out,
                 "rendered without its thread (every thread is left out in the row shown)")):
            _, how = previews.render_preview(run.cli, source, run.work, up=[0, 0, 1], threads=threads)
            check(how == wanted, f"{what}: {how}, not {wanted}")
    finally:
        previews.run = real
    print(f"the nut: {bored:.3f} mm3, rendered with {staged[0]:.3f} mm3")
    check(prism - bore_of(height, d) < staged[0] < bored - 1.0, f"the nut rendered has {staged[0]} mm3: no thread")
    check(all(abs(v - bored) < 1e-3 for v in staged[1:]), f"the nuts without a thread have {staged[1:]} mm3")


BLOCK = [{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-8, -8], "length": 16, "width": 16,
                                        "height": 6, "operation": "new_body"}},
         {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 4.2,
                                        "height": 6, "operation": "cut"}}]
STUD = [{"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 14,
                                       "height": 4, "operation": "new_body"}},
        {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 6,
                                       "height": 20, "operation": "join"}}]


def check_supplied(run, libraries):
    """A slot nut and a stud made from solids that a supplier would give."""
    folders = {name: os.path.join(run.work, name) for name in ("source", "groups", "out")}
    for name in ("source", "groups"):
        os.makedirs(folders[name])
    for name, commands in (("nut", BLOCK), ("stud", STUD)):
        design = run.make(f"supplied-{name}", commands)
        run.call([run.cli, "export", design, os.path.join(folders["source"], f"{name}.step")], f"{name}.step")
    parts = [{"id": "slot-nut", "name": "Slot nut", "category": "nuts", "source": "nut.step", "make": "solid",
              "threads": [{"designation": "M5", "by": "Thread"}],
              "rows": [{"name": size, "select": {"Thread": size}, "values": {}} for size in ("M5", "M4", "M6")]},
             {"id": "stud", "name": "Levelling stud M6", "category": "feet", "source": "stud.step", "make": "solid",
              "threads": [{"designation": "M6", "external": True}]}]
    with open(os.path.join(folders["groups"], "parts.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(parts, f, indent=1)
    run.call([sys.executable, os.path.join(libraries, "make-profile-library.py"), "--cli", run.cli,
              "--source", folders["source"], "--groups", folders["groups"], "--out", folders["out"],
              "--work", run.work, "--no-render", "--strict"], "the profile generator")

    def threads(what):
        return {"expect": {"query": {"query": "threads"}, "result": EXPECTED[what]}}

    # The three sizes one after the other in one run.
    sizes = [step for size in SIZES for step in (
        {"cmd": "apply_configuration", "name": size}, threads(size),
        {"expect": {"total_volume": VOLUMES[size], "tolerance": 1e-3}})]
    run.expect("check-slot-nut", sizes, os.path.join(folders["out"], "nuts", "slot-nut.mitcad"))
    run.expect("check-stud", [threads("stud")], os.path.join(folders["out"], "feet", "stud.mitcad"))
    print("the slot nut's three sizes and the stud have their threads")


SIZES = {"M4": (4.0, 0.7), "M5": (5.0, 0.8), "M6": (6.0, 1.0)}
EXPECTED = {size: [{"standard": "custom", "major_diameter": d, "pitch": p, "internal": True, "modeled": False}]
            for size, (d, p) in SIZES.items()}
EXPECTED["stud"] = [{"designation": "M6x1", "internal": False, "modeled": False}]
# The bore to the micrometre, as ISO 724 lists it (M5: 4.134 mm).
VOLUMES = {size: 16 * 16 * 6 - bore_of(6, round(d - MINOR_PITCHES * p, 3)) for size, (d, p) in SIZES.items()}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    libraries, work = os.path.abspath(args.libraries), work_folder(os.path.abspath(args.work))
    sys.path.insert(0, libraries)
    import library_previews as previews
    import script_designs

    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    run = Runner(os.path.abspath(args.cli) if os.path.exists(args.cli) else args.cli, work)
    fasteners = load(libraries, "make-fastener-library")
    check_fasteners(fasteners, previews)
    profiles = load(libraries, "make-profile-library")
    check_groups(profiles, libraries)
    check_middle(profiles)
    check_scripts(script_designs, previews, libraries)
    check_pictures(run, fasteners, previews)
    check_supplied(run, libraries)
    if FAILURES:
        sys.exit("library threads: FAILED:\n" + "\n".join(FAILURES))
    print("library threads: passed")


if __name__ == "__main__":
    main()
