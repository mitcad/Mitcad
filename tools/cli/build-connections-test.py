#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The parts library's connections (mitcad#7472) on its real profiles, with
the real kernel: a post with a bar on it for each connection, of the 20 x 20
I-type slot 5 and B-type slot 6 profiles and of the 30 x 30 B-type slot 8
for the quick connectors.

The profiles' and the connectors' designs are those of the generated parts
library in the folder MITCAD_PROFILES_LIBRARY (skipped without it: they are
made from the supplier's files; a connection whose connector it does not have
fails); their build blocks, mount frames and the connections are this source
tree's group files, the screws are made here by their generator. Nothing goes
over the network. For each connection:

- the material its holes take from the post and from the bar is what is
  worked out here from the section's curves;
- no part cuts another, but a screw the core it is threaded into and a
  connector the lips it grips (the bodies of one connector do cut each other
  in the supplier's file: a quick connector's bolt, spring and barrel);
- the axis of its screw is the axis of the holes it goes through, in the bar
  and in the post;
- every feature of the timeline is ok, and the thread is in the bar's core at
  its size and depth. The cores here are as wide as the thread's drill or
  wider (slot 5: 4.3 mm, M5's drill 4.2 mm; slot 6: listed 5 mm for M6, and
  its drawn bore can be wider and in pieces, core_of), so nothing is drilled and
  the bore keeps its diameter (mitcad#8176); the same for End Machining on a
  profile, and None on the connection takes the thread away.

  python3 build-connections-test.py --cli <mitcad-cli> --libraries <tools/libraries> --work <folder>

With --pictures nothing is measured: every connection is rendered as the
library's generator does it, <work>/pictures/<id>.png, and named as its
preview in the library in <work>, which is fetched into <work>/cache; the
design <work>/look.mitcad has two posts of the first profile (used by
tools/ui-build-connections-look.sh).
"""

import argparse
import copy
import importlib.util
import json
import math
import os
import shutil
import stat
import subprocess
import sys

import test_time_scale

PROFILES = ["p20x20-i5", "p20x20-b6", "p30x30-b8"]
CONNECTIONS = {
    "p20x20-i5": ["standard-i5", "direct-i5", "counterbored-i5"],
    "p20x20-b6": ["direct-b6", "counterbored-b6", "quick-b6-0", "quick-b6-90"],
    "p30x30-b8": ["quick-b8-0", "quick-b8-90"],
}
LENGTH = 100.0
PITCH = 60.0
FAILURES = []


def check(condition, text):
    if condition:
        print(f"ok   {text}")
    else:
        FAILURES.append(text)


def load(path, name):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def millimetres(value):
    return float(value.split()[0]) if isinstance(value, str) else float(value)


# ---------------------------------------------------------------------
# The library of this test.

def with_frames(design, entry, build):
    """A part's design with the mount frames its group file gives it: those
    listed, or the core bore's of a section found by itself."""
    frames = entry.get("frames")
    if not isinstance(frames, list):
        frames = [{"name": f["name"], "origin": [0, 0, 0], "z": [0, 0, -1], "x": [1, 0, 0]}
                  for f in build["frames"] if f["kind"] == "bore"]
    features = design["features"]
    last = max(int(f["uid"][1:]) for f in features)
    for frame in frames:
        name = f"mount:{frame['name']}"
        geometry = {"origin": frame["origin"], "normal": frame["z"], "x_axis": frame["x"]}
        there = next((f for f in features if f["name"] == name), None)
        if there is None:
            last += 1
            features.append({"uid": f"F{last}", "name": name, "type": "joint_origin", "geometry": geometry})
        else:
            there["geometry"] = geometry


def make_library(args, folder, generator, connections, execute):
    """The library: the fasteners made, the other parts taken with this
    tree's blocks and frames. Returns the connections it can have."""
    execute("the screws made", [sys.executable, os.path.join(args.libraries, "make-fastener-library.py"),
                                "--cli", args.cli, "--out", folder, "--sizes", "M5,M6",
                                "--standards", "iso7380-1,iso4762,din7984", "--version", "1.0.0", "--no-render"])
    with open(os.path.join(args.source, "mitcad-library.json"), encoding="utf-8") as f:
        made = {c["id"]: c for c in json.load(f)["components"]}
    with open(os.path.join(folder, "mitcad-library.json"), encoding="utf-8") as f:
        manifest = json.load(f)
    entries = {e["id"]: e for e in generator.read_groups(os.path.join(args.libraries, "profiles"), set())[0]}
    ways = []
    for connection in connections:
        body = (connection.get("part") or {}).get("component")
        if body and body not in made:
            check(False, f"{connection['id']} is not checked: the library in MITCAD_PROFILES_LIBRARY has no {body} "
                         f"(make-profile-library.py --only {body} makes it)")
            continue
        ways.append(connection)
    wanted = PROFILES + sorted({c["part"]["component"] for c in ways if c.get("part")})
    for part in wanted:
        component = {k: made[part][k] for k in ("id", "path", "name", "designation") if k in made[part]}
        component["build"] = generator.part_build(entries[part])
        with open(os.path.join(args.source, component["path"]), encoding="utf-8") as f:
            design = json.load(f)
        with_frames(design, entries[part], component["build"])
        target = os.path.join(folder, component["path"])
        os.makedirs(os.path.dirname(target), exist_ok=True)
        with open(target, "w", encoding="utf-8") as f:
            json.dump(design, f)
        manifest["components"].append(component)
    manifest["connections"] = ways
    with open(os.path.join(folder, "mitcad-library.json"), "w", encoding="utf-8") as f:
        json.dump(manifest, f, indent=1)
    execute("the library's folder a repository", ["git", "init", "-q", "-b", "main", folder])
    record_library(args, folder, execute, "the parts")
    return ways


# ---------------------------------------------------------------------
# What a hole across a profile takes, from the section's curves.

def section_of(path):
    """The lines, arcs and circles of a profile's section."""
    with open(path, encoding="utf-8") as f:
        sketch = next(f for f in json.load(f)["features"] if f["type"] == "sketch")
    points = {e["id"]: e["at"] for e in sketch["entities"] if e["type"] == "point"}
    curves = []
    for e in sketch["entities"]:
        if e["type"] == "point" or e.get("construction"):
            continue
        if e["type"] == "line":
            curves.append(("line", points[e["start"]], points[e["end"]]))
        elif e["type"] == "circle":
            curves.append(("arc", points[e["center"]], e["radius"], 0.0, 2 * math.pi))
        else:
            c, s, t = (points[e[k]] for k in ("center", "start", "end"))
            start = math.atan2(s[1] - c[1], s[0] - c[0])
            sweep = (math.atan2(t[1] - c[1], t[0] - c[0]) - start) % (2 * math.pi)
            curves.append(("arc", c, math.dist(c, s), start, sweep))
    return curves


def material_at(curves, y):
    """Where the section is solid along X at `y`: its [from, to] ranges."""
    crossings = []
    for curve in curves:
        if curve[0] == "line":
            (x0, y0), (x1, y1) = curve[1:]
            if (y0 > y) != (y1 > y):
                crossings.append(x0 + (x1 - x0) * (y - y0) / (y1 - y0))
            continue
        _, (cx, cy), radius, start, sweep = curve
        if abs(y - cy) >= radius:
            continue
        across = math.sqrt(radius ** 2 - (y - cy) ** 2)
        for x in (across, -across):
            if (math.atan2(y - cy, x) - start) % (2 * math.pi) <= sweep:
                crossings.append(cx + x)
    crossings.sort()
    if len(crossings) % 2:
        sys.exit(f"FAIL: the section is open at y = {y}")
    return list(zip(crossings[::2], crossings[1::2]))


def drilled(curves, diameter, start, depth=None, point=True):
    """The material a hole along +X through the section's middle takes, from
    x = `start` on: through, or `depth` deep with the 118 degree drill point
    after it."""
    steps, radius = 4001, diameter / 2
    end = math.inf if depth is None else start + depth
    tip = 0.0 if depth is None or not point else radius / math.tan(math.radians(59))
    total = 0.0
    for i in range(steps):
        y = -radius + diameter * (i + 0.5) / steps
        half = math.sqrt(radius ** 2 - y ** 2)
        for low, high in material_at(curves, y):
            length = min(high, end) - max(low, start)
            if length > 0:
                total += 2 * half * length
            low, high = max(low, end), min(high, end + tip)
            if high <= low:
                continue
            for k in range(20):
                x = low + (high - low) * (k + 0.5) / 20
                here = radius * (1 - (x - end) / tip)
                if here > abs(y):
                    total += 2 * math.sqrt(here ** 2 - y ** 2) * (high - low) / 20
    return total * diameter / steps


def taken(curves, half, slot, connection):
    """What the connection's holes take from the bar and from the post."""
    of_bar = of_post = 0.0
    for machining in connection["machining"]:
        hole = machining["hole"]
        diameter = millimetres(hole["diameter"])
        if machining["on"] == "a" and machining["frame"] == "end":
            continue  # inside the core bore: nothing (checked below)
        if machining["on"] == "a":
            of_bar += drilled(curves, diameter, -half, half + millimetres(hole["past_core"]))
            continue
        of_post += drilled(curves, diameter, -half)
        if hole.get("kind"):
            depth = millimetres(slot["depth"])
            of_post += drilled(curves, millimetres(hole["kind"]["diameter"]), -half, depth, point=False)
            of_post -= drilled(curves, diameter, -half, depth, point=False)
    return of_bar, of_post


# ---------------------------------------------------------------------
# The designs.

def off_axis(point, on, along):
    """How far a point is from a line."""
    d = [point[i] - on[i] for i in range(3)]
    t = sum(d[i] * along[i] for i in range(3))
    return math.sqrt(max(0.0, sum(c * c for c in d) - t * t))


def end_hole(connection):
    """The threaded hole a connection makes in the bar's end, if any."""
    holes = (m["hole"] for m in connection["machining"] if m["on"] == "a" and m["frame"] == "end")
    return next((h for h in holes if h.get("thread")), None)


def all_ok(timeline, text):
    failed = [(f["name"], f["status"], f.get("error")) for f in timeline["features"] if f["status"] != "ok"]
    check(not failed, f"{text}: every feature ok {failed or ''}")


def threads_of(threads, owner):
    """The threads by the component whose body they are in."""
    found = {}
    for thread in threads:
        found.setdefault(owner[thread["body"]], []).append(thread)
    return found


def core_of(curves):
    """The diameters of the core bore as drawn, of the circle or of each
    piece that the core's grooves leave of it: the innermost ring round the
    section's middle. The size a profile lists for its thread can be less."""
    rings = [2 * c[2] for c in curves if c[0] == "arc" and math.hypot(*c[1]) < 0.05]
    return [d for d in rings if d <= min(rings) + 0.1]


def threaded(found, hole, bores, end, text):
    """One thread of the hole's size, as deep as it from the profile's end at
    z = `end`, on the core bore (`bores`, core_of) as wide as it was: listed
    for each piece of the bore."""
    features = {thread["feature"] for thread in found}
    check(len(features) == 1, f"{text}: one thread ({len(features)}, on {len(found)} of {len(bores)} pieces)")
    for thread in found:
        z = sorted((thread["start"][2], thread["end"][2]), key=lambda v: abs(v - end))
        check(thread["designation"].split("x")[0] == hole["thread"] and abs(z[0] - end) < 1e-3
              and abs(abs(z[1] - z[0]) - millimetres(hole["depth"])) < 1e-3,
              f"{text}: {thread['designation']} from z = {z[0]:.3f} to {z[1]:.3f}")
        check(any(abs(2 * thread["radius"] - bore) < 0.02 for bore in bores),
              f"{text}: the bore {2 * thread['radius']:.3f} mm wide, drawn {bores}")


def frame_of(profile, build, ways, url, work, execute, cli):
    """A post, a bar for each connection on it, a post alone and, where the
    connections thread the core, one with that thread as its End Machining;
    the connections' previews before each, the timeline after each and the
    design's measures at the end. The first threaded connection is then
    taken away."""
    post_length = PITCH * (len(ways) + 1)
    part = {"library": "mitcad-parts", "url": url, "rev": "HEAD", "component": profile}
    steps = [{"cmd": "build_place", "part": part, "at": {"point": [0, 0, 0]}, "length": post_length},
             {"cmd": "build_place", "part": part, "at": {"point": [500, 0, 0]}, "length": post_length}]
    tapped = next((c for c in ways if end_hole(c)), None)
    if tapped:
        hole = {k: end_hole(tapped)[k] for k in ("diameter", "depth", "thread")}
        steps += [{"cmd": "build_place", "part": part, "at": {"point": [1000, 0, 0]}, "length": post_length,
                   "name": "Machined"},
                  {"cmd": "build_edit", "component": "Machined", "machining": [{"end": "b", "hole": hole}]}]
    previews, placings = [], []
    for i, connection in enumerate(ways):
        fields = {"part": part, "length": LENGTH,
                  "at": {"occurrence": "O1", "geometry": {"mount": "F1:mount(slot_x+_1)"},
                         "offset": PITCH * (i + 0.5)},
                  "connection": {"library": "mitcad-parts", "url": url, "rev": "HEAD", "id": connection["id"]}}
        previews.append(len(steps))
        steps.append({"query": {"query": "build_preview", **fields}})
        placings.append(len(steps))
        steps += [{"cmd": "build_place", **fields}, {"query": {"query": "timeline"}}]
    steps += [{"query": {"query": "build_junctions"}}, {"query": {"query": "threads"}},
              {"query": {"query": "bodies", "properties": True}},
              {"query": {"query": "interference", "min_volume": 0.001}}]
    name = f"frame-{profile}"
    with open(os.path.join(work, f"{name}.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    execute(name, [cli, "run", f"{name}.json", "--answers", f"{name}-answers.json", "--save", f"{name}.mitcad"])
    with open(os.path.join(work, f"{name}-answers.json"), encoding="utf-8") as f:
        answers = json.load(f)

    curves = section_of(os.path.join(work, "library", "profiles", f"{profile}.mitcad"))
    half = millimetres(build["section"]["width"]) / 2
    volumes, owner = {}, {}
    for body in answers[-2]:
        volumes[body["component"]] = volumes.get(body["component"], 0.0) + body["volume"]
        owner[body["uid"]] = body["component"]
    post, alone = answers[0]["component"], answers[1]["component"]
    area = volumes[alone] / post_length
    threads = threads_of(answers[-3], owner)
    bore = next((millimetres(f["diameter"]) for f in build["frames"] if f["kind"] == "bore"), None)
    drawn = core_of(curves)
    machined = answers[2]["component"] if tapped else None
    if tapped:
        threaded(threads.get(machined, []), hole, drawn, post_length, f"{profile}: End Machining")

    def near(made, wanted, text):
        check(abs(made - wanted) <= 0.02 + 0.003 * wanted, f"{text}: {made:.3f} mm3, by hand {wanted:.3f}")

    # Which component is whose: a connection's bar and its parts.
    group, bars, from_post = {}, {}, 0.0
    for connection, preview, placing in zip(ways, previews, placings):
        label, placed = connection["id"], answers[placing]
        check(placed["warnings"] == [], f"{label}: no warning ({placed['warnings']})")
        bar = placed["component"]
        bars[bar] = label
        of_bar, of_post = taken(curves, half, build["slot"], connection)
        from_post += of_post
        near(area * LENGTH - volumes[bar], of_bar, f"{label}: from the bar")
        all_ok(answers[placing + 1], label)
        if end_hole(connection):
            threaded(threads.get(bar, []), end_hole(connection), drawn, 0.0, label)
        else:
            check(bar not in threads, f"{label}: no thread")
        # Its screw on the axis of every hole it goes through.
        shown = answers[preview]["connection"]
        if connection.get("screws"):
            frame = shown["parts"][-1]["frame"]
            holes = shown["holes"]
            check(len(holes) == 2 and {h["component"] for h in holes} == {post, bar},
                  f"{label}: a hole in the bar and one in the post")
            for hole in holes:
                beside = off_axis(frame["origin"], hole["at"], hole["direction"])
                turn = abs(sum(frame["z_axis"][k] * hole["direction"][k] for k in range(3)))
                check(beside < 1e-6 and turn > 1 - 1e-9,
                      f"{label}: the screw on the hole's axis (off {beside:.7f} mm, {turn:.9f})")
        else:
            check(len(shown["holes"]) == 1, f"{label}: one hole, in the bar")
    near(area * post_length - volumes[post], from_post, f"{profile}: from the post")
    if tapped:
        near(area * post_length - volumes[machined], 0.0, f"{profile}: End Machining takes nothing")

    # The parts of each connection: made after its bar, before the next.
    current = None
    for component in sorted(volumes, key=lambda c: int(c[1:])):
        if component in bars:
            current = bars[component]
        elif component not in (post, alone, machined):
            group[component] = current
    by_id = {c["id"]: c for c in ways}
    for pair in answers[-1]["pairs"]:
        a, b = owner[pair["a"]], owner[pair["b"]]
        if a in group and pair["occurrences"][0] == pair["occurrences"][1]:
            continue  # one connector's own bodies, as the supplier drew them
        volume = pair.get("remaining_volume", pair["volume"])
        label = group.get(a) or group.get(b)
        parts = [c for c in (a, b) if c in group]
        allowed = 0.01
        if len(parts) == 1:
            connection = by_id[label]
            other = b if parts[0] == a else a
            if bars.get(other) == label and connection.get("screws"):
                # The thread: the ring between it and the core bore.
                size = millimetres(connection["screws"][0]["screw"]["config"][1:].split("x")[0])
                allowed = math.pi / 4 * (size ** 2 - (bore - 0.35) ** 2) * 15
            elif connection.get("part"):
                # A connector's teeth, 0.2 mm into the lips or the bore.
                allowed = 25.0
        check(volume <= allowed, f"{profile}: {a} and {b} ({label or 'profiles'}) overlap {volume:.3f} mm3, "
                                 f"at most {allowed:.3f}")

    # None on a connection takes its thread away.
    if not tapped:
        return
    bar = next(b for b, label in bars.items() if label == tapped["id"])
    junction = next(j["id"] for j in answers[-4]["junctions"] if j["id"].startswith(f"{bar}:"))
    steps = [{"cmd": "build_connect", "junction": junction, "disconnect": True},
             {"query": {"query": "timeline"}}, {"query": {"query": "threads"}},
             {"query": {"query": "bodies", "properties": True}}]
    with open(os.path.join(work, f"{name}-none.json"), "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    execute(f"{name} none", [cli, "run", f"{name}-none.json", "--open", f"{name}.mitcad",
                             "--answers", f"{name}-none-answers.json"])
    with open(os.path.join(work, f"{name}-none-answers.json"), encoding="utf-8") as f:
        _, timeline, left, bodies = json.load(f)
    all_ok(timeline, f"{tapped['id']} taken away")
    check(all(owner.get(t["body"]) != bar for t in left), f"{tapped['id']} taken away: no thread in the bar")
    near(area * LENGTH - sum(b["volume"] for b in bodies if b["component"] == bar), 0.0,
         f"{tapped['id']} taken away: from the bar")


def record_library(args, folder, execute, what):
    """The library's folder as it is now, its next version, fetched."""
    git = ["git", "-C", folder]
    execute(f"{what} added", git + ["add", "-A"])
    execute(f"{what} recorded", git + ["-c", "user.name=T", "-c", "user.email=t@example.invalid",
                                       "commit", "-q", "-m", what])
    execute(f"{what} fetched", [args.cli, "library", "fetch", folder])


def make_pictures(args, folder, generator, ways, work, execute):
    """Each connection on two pieces of its profile, rendered; the library
    with them as its previews; and the design to join in the application."""
    url = folder.replace(os.sep, "/")
    with open(os.path.join(folder, "mitcad-library.json"), encoding="utf-8") as f:
        manifest = json.load(f)
    components = {c["id"]: c for c in manifest["components"]}
    entries = {c["id"]: c for c in manifest["connections"]}
    os.makedirs(os.path.join(work, "pictures"))
    os.makedirs(os.path.join(folder, "previews"), exist_ok=True)
    for profile, names in CONNECTIONS.items():
        for name in names:
            if name not in ways:
                continue
            commands = generator.connection_design(ways[name], components[profile], url)
            with open(os.path.join(work, f"{name}.json"), "w", encoding="utf-8") as f:
                json.dump(commands, f, indent=1)
            picture = os.path.join("pictures", f"{name}.png")
            execute(f"{name} joined", [args.cli, "run", f"{name}.json", "--save", f"{name}.mitcad"])
            execute(f"{name} pictured", [args.cli, "render", f"{name}.mitcad", "-o", picture, "--view", "Connection",
                                         "--size", "512x512", "--samples", "64", "--time-limit", "60"])
            preview = f"previews/connection-{name}.png"
            shutil.copyfile(os.path.join(work, picture), os.path.join(folder, preview))
            entries[name]["preview"] = preview
    with open(os.path.join(folder, "mitcad-library.json"), "w", encoding="utf-8") as f:
        json.dump(manifest, f, indent=1)
    record_library(args, folder, execute, "the pictures")
    part = {"library": "mitcad-parts", "url": url, "rev": "HEAD", "component": PROFILES[0]}
    with open(os.path.join(work, "look.json"), "w", encoding="utf-8") as f:
        json.dump([{"cmd": "build_place", "part": part, "at": {"point": [x, 0, 0]}, "length": 500, "name": name}
                   for x, name in ((0, "Left"), (220, "Right"))], f, indent=1)
    execute("the design to join", [args.cli, "run", "look.json", "--save", "look.mitcad"])


def writable_again(func, path, _error):
    """Clears the read-only flag git gives its object files and retries: on
    Windows a read-only file cannot be removed."""
    os.chmod(path, stat.S_IWRITE | stat.S_IREAD)
    func(path)


def remove_folder(folder):
    if sys.version_info >= (3, 12):
        shutil.rmtree(folder, onexc=writable_again)
    else:
        shutil.rmtree(folder, onerror=writable_again)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--libraries", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--pictures", action="store_true")
    args = parser.parse_args()
    args.source = os.environ.get("MITCAD_PROFILES_LIBRARY", "")
    if not args.source:
        print("build connections: skipped (set MITCAD_PROFILES_LIBRARY to the generated parts library's folder)")
        return 0
    args.cli, args.libraries = os.path.abspath(args.cli), os.path.abspath(args.libraries)
    work = os.path.abspath(args.work)
    if os.path.isdir(work):
        remove_folder(work)  # the last run's
    os.makedirs(work)
    config = os.path.join(work, "gitconfig")
    with open(config, "w", encoding="utf-8"):
        pass
    environment = dict(os.environ, MITCAD_LIBRARIES_DIR=os.path.join(work, "cache"), GIT_CONFIG_NOSYSTEM="1",
                       GIT_CONFIG_GLOBAL=config, PYTHONDONTWRITEBYTECODE="1")

    def execute(name, command):
        done = subprocess.run(command, cwd=work, env=environment, capture_output=True, text=True, encoding="utf-8",
                              errors="replace", timeout=test_time_scale.limit(100), check=False)
        if done.returncode != 0:
            sys.exit(f"FAIL: {name} ({done.returncode}):\n{done.stdout}{done.stderr}")
        print(f"ok   {name}")

    sys.dont_write_bytecode = True
    sys.path.insert(0, args.libraries)
    generator = load(os.path.join(args.libraries, "make-profile-library.py"), "make_profile_library")
    every = {c["id"]: c for c in generator.read_connections(os.path.join(args.libraries, "profiles"))}
    asked = [copy.deepcopy(every[name]) for names in CONNECTIONS.values() for name in names]
    folder = os.path.join(work, "library")
    ways = {c["id"]: c for c in make_library(args, folder, generator, asked, execute)}
    if args.pictures:
        make_pictures(args, folder, generator, ways, work, execute)
        return 0
    with open(os.path.join(folder, "mitcad-library.json"), encoding="utf-8") as f:
        builds = {c["id"]: c.get("build") for c in json.load(f)["components"]}
    for profile in PROFILES:
        frame_of(profile, builds[profile], [ways[n] for n in CONNECTIONS[profile] if n in ways],
                 folder.replace(os.sep, "/"), work, execute, args.cli)
    for failure in FAILURES:
        print(f"FAIL: {failure}")
    return 1 if FAILURES else 0


if __name__ == "__main__":
    sys.exit(main())
