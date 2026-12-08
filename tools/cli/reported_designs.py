# SPDX-License-Identifier: MIT
"""Shared helpers of the cli tests on reporters' designs (mitcad#3748).

A reporter's design lies in a folder of its own under MITCAD_MITCAD_REPORTED
(never committed), as a `.mitcad` file or inside the report's `.zip`. A test
finds it by its content id (the first 8 hex digits of its SHA-256, or of the
archive that holds it) and copies it into the test's work folder, so that
nothing is written beside the reported files. A test whose design's id is
not known yet finds the one design in the folder whose features are those of
the report (`wanted`); a design there that is not the report's fails the
test rather than skipping it.

`run` runs mitcad-cli on a design with a script, optionally previewing a
command (`--preview`), asking a query (`--query`) and saving the result
(`--save`).
"""

import hashlib
import json
import math
import os
import subprocess
import sys
import zipfile


def fail(message):
    print(f"FAIL: {message}")
    sys.exit(1)


def check(condition, message):
    if not condition:
        fail(message)


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def _candidates(folder):
    """(name, bytes, ids) of every design in `folder`: its `.mitcad` files
    and the `.mitcad` files inside its `.zip` archives; `ids` are the
    design's content id and, for one in an archive, the archive's."""
    found = []
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not os.path.isfile(path):
            continue
        lower = name.lower()
        if lower.endswith(".mitcad"):
            with open(path, "rb") as f:
                data = f.read()
            found.append((name, data, {content_id(data)}))
        elif lower.endswith(".zip"):
            with open(path, "rb") as f:
                archive = content_id(f.read())
            with zipfile.ZipFile(path) as z:
                for info in z.infolist():
                    if info.filename.lower().endswith(".mitcad"):
                        data = z.read(info)
                        found.append((f"{name}/{info.filename}", data, {content_id(data), archive}))
    return found


def find_design(work, folder_name, skip, ids=(), wanted=None):
    """The reporter's design copied into `work` as `reported.mitcad`, or None
    after the skip line `skip (...)` when the folder or the design is not
    there. `ids`: the content ids of the design or of its archive (any one
    finds it); without them, the one design whose loaded JSON `wanted`
    accepts."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, folder_name)
    if not reported or not os.path.isdir(folder):
        print(f"{skip} (MITCAD_MITCAD_REPORTED/{folder_name} is not there)")
        return None
    candidates = _candidates(folder)
    if ids:
        chosen = [c for c in candidates if c[2] & set(ids)]
        if not chosen:
            print(f"{skip} (no design {' or '.join(ids)} in {folder})")
            return None
        # One design, found in the folder and in an archive alike.
        name, data, _ = chosen[0]
    else:
        if not candidates:
            print(f"{skip} (no design in {folder})")
            return None
        matching = []
        for name, data, found_ids in candidates:
            try:
                design = json.loads(data.decode("utf-8"))
            except (UnicodeDecodeError, ValueError):
                continue
            if wanted(design):
                matching.append((name, data, found_ids))
        distinct = {content_id(data) for _, data, _ in matching}
        check(matching, f"no design in {folder} has the reported features "
                        f"({', '.join(c[0] for c in candidates)})")
        check(len(distinct) == 1, f"several designs in {folder} have the reported features: "
                                  f"{', '.join(c[0] for c in matching)}; name the test's by its id")
        name, data, _ = matching[0]
    os.makedirs(work, exist_ok=True)
    design = os.path.join(work, "reported.mitcad")
    with open(design, "wb") as out:
        out.write(data)
    print(f"the design {name} ({content_id(data)}) from {folder_name}/")
    return design


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def feature(design, name):
    """The feature named `name` in a loaded design, failing without it."""
    found = [f for f in design.get("features", []) if f.get("name") == name]
    check(len(found) == 1, f"the design has {len(found)} features named {name}, not 1")
    return found[0]


def value(design, v):
    """A definition's value as a number: a number, a parameter's name or
    an expression whose parameter the design stores with its value."""
    if isinstance(v, bool):
        fail(f"{v} is no number")
    if isinstance(v, (int, float)):
        return float(v)
    if isinstance(v, dict) and "value" in v:
        return value(design, v["value"])
    for p in design.get("parameters", []):
        if p.get("name") == v:
            return float(p["value"])
    fail(f"the design has no parameter {v!r}")
    return 0.0


def run(cli, work, case, design, steps, preview=None, query=None, save=None):
    """mitcad-cli run of the script `steps` on `design`; returns the
    preview's answer of `preview` (a command) and the answer of `query`,
    each None when not asked; with `save` the design is written there."""
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#3748: {case}."}] + steps, f, indent=1)
    arguments = [cli, "run", script, "--open", design]
    answers = {}
    for key, request in (("preview", preview), ("query", query)):
        if request is None:
            continue
        asked = os.path.join(work, f"{case}-{key}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(request, f, indent=1)
        answers[key] = os.path.join(work, f"{case}-{key}-answer.json")
        arguments += [f"--{key}", asked, answers[key]]
    if save is not None:
        arguments += ["--save", save]
    done = subprocess.run(arguments, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    if done.returncode != 0:
        fail(f"{case}: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    result = []
    for key in ("preview", "query"):
        result.append(load(answers[key]) if key in answers else None)
    return result


def dist(a, b):
    return math.dist(a, b)


def along(arrow, length):
    """The point `length` along a size arrow from its origin."""
    return [arrow["origin"][i] + length * arrow["direction"][i] for i in range(3)]


def off_line(p, origin, direction):
    """The distance of `p` from the line through `origin` along the unit
    `direction`."""
    d = [p[i] - origin[i] for i in range(3)]
    t = sum(d[i] * direction[i] for i in range(3))
    return math.sqrt(max(0.0, sum(x * x for x in d) - t * t))


def turned(v, axis, angle):
    """`v` turned by `angle` about the unit `axis` (right-handed)."""
    c, s = math.cos(angle), math.sin(angle)
    k = axis
    cross = [k[1] * v[2] - k[2] * v[1], k[2] * v[0] - k[0] * v[2], k[0] * v[1] - k[1] * v[0]]
    dot = sum(k[i] * v[i] for i in range(3))
    return [v[i] * c + cross[i] * s + k[i] * dot * (1.0 - c) for i in range(3)]
