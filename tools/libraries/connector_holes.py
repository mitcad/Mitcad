# SPDX-License-Identifier: MIT
"""The fastener holes of a BUILD connector (mitcad#3653), read from its
supplier's STEP file, and the hole frames the parts library lists for them.

A connector is fastened through its holes: a nut, a screw (and a washer)
in every hole of a face that mates with a profile's slot. The group files
(tools/libraries/profiles/*.json) list the connector's face frames (where
it seats, `mount_a`, `mount_b`) and, from this module, one frame of kind
`hole` per through hole of each such face: at the hole's centre on the
face, its z as the face frame's (into the profile), its x along an
elongated hole (else the face frame's), with the hole's `diameter` and an
elongated hole's `length`. Each `fasteners[]` entry lists its face's hole
frames in `frames`; Build puts hardware in those of them that lie over a
slot.

A hole is read from the inner loops of the flat faces parallel to the face
frame, on its plane and up to 20 mm behind it (into the connector): the
loops that overlap make one hole, and the narrowest of them, 3.9 mm to
14.5 mm across (the holes of M3 to M12 screws), is its bore. Its centre
and size are the bore's extent in the face's plane (a round hole's circle,
an elongated hole's two ends and sides). A hole goes through: its loops
lie on two planes (a recess on the face around it, a centring key's, or a
counterbore on the far side is wider than the bore and only says so), or
it is seen from behind only (its side on the face opens into a recess). A
loop on the face alone is a recess's or a groove's. A hole that lies on
two coplanar face frames (a flat plate's arms) is the nearer frame's. Only
faces that mate with a slot get hole frames: a cube connector's screw goes
into the profile end's bore, on its face frame.

    python3 connector_holes.py --source <folder of the supplier's files> \\
        [--groups tools/libraries/profiles] [--only id,id] [--write]

lists, per connector, its faces' holes and the frames; with --write the
group files get them (the hole frames replaced, the rest as written).
make-profile-library.py reads the holes of the same source when it makes
the part and warns of a hole frame that lies on none of them.
"""

import argparse
import glob
import json
import math
import os
import re
import sys

# The holes of M3 to M12 screws, across (mm).
SMALLEST = 3.9
LARGEST = 14.5
# A loop on the face frame's plane, how far behind it a hole's other
# loops lie, and a hole frame on its hole (mm).
ON_PLANE = 0.05
BEHIND = 20.0
ON_HOLE = 0.5


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def sub(a, b):
    return [x - y for x, y in zip(a, b)]


def add(a, b):
    return [x + y for x, y in zip(a, b)]


def scale(a, s):
    return [x * s for x in a]


def norm(a):
    return math.sqrt(dot(a, a))


def unit(a):
    n = norm(a)
    return [x / n for x in a] if n > 1e-12 else a


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def square_to(z):
    """A unit vector square to z."""
    other = [1.0, 0.0, 0.0] if abs(z[0]) < 0.9 else [0.0, 1.0, 0.0]
    return unit(cross(z, other))


# ---------------------------------------------------------------------
# A STEP file's entities, as far as the holes need them.

ENTITY = re.compile(r"#(\d+)\s*=\s*(.*?);\s*(?=#\d+\s*=|ENDSEC)", re.S)


def split_args(text):
    """The top-level arguments of `NAME(a, b, (c, d))`, as texts."""
    out, depth, current, quoted = [], 0, [], False
    for ch in text:
        if quoted:
            current.append(ch)
            if ch == "'":
                quoted = False
            continue
        if ch == "'":
            quoted = True
            current.append(ch)
        elif ch == "(":
            depth += 1
            current.append(ch)
        elif ch == ")":
            depth -= 1
            current.append(ch)
        elif ch == "," and depth == 0:
            out.append("".join(current).strip())
            current = []
        else:
            current.append(ch)
    if current:
        out.append("".join(current).strip())
    return out


def refs(text):
    return [int(r) for r in re.findall(r"#(\d+)", text)]


def numbers(text):
    return [float(v) for v in re.findall(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?", text)]


class Step:
    """A STEP file's simple entities by id: (type, its argument texts)."""

    def __init__(self, path):
        with open(path, encoding="latin-1") as f:
            text = f.read()
        start = text.find("DATA;")
        self.entities = {}
        for m in ENTITY.finditer(text, start if start >= 0 else 0):
            body = m.group(2).strip()
            name = re.match(r"([A-Z0-9_]*)\s*\(", body)
            if not name or not name.group(1):
                continue  # a complex entity: its edge's vertices stand for it
            inner = body[name.end():body.rfind(")")]
            self.entities[int(m.group(1))] = (name.group(1), split_args(inner))
        self.transformed = any(t == "ITEM_DEFINED_TRANSFORMATION" for t, _ in self.entities.values())
        self.metres = any(t == "SI_UNIT" and ".METRE." in " ".join(a) and ".MILLI." not in " ".join(a)
                          for t, a in self.entities.values())

    def get(self, ref):
        return self.entities.get(ref, ("", []))

    def point(self, ref):
        kind, args = self.get(ref)
        if kind not in ("CARTESIAN_POINT", "DIRECTION"):
            return None
        return numbers(args[-1])[:3]

    def vertex(self, ref):
        kind, args = self.get(ref)
        if kind != "VERTEX_POINT":
            return None
        return self.point(refs(args[1])[0])

    def placement(self, ref):
        """An AXIS2_PLACEMENT_3D: its origin, z and x (None when not given)."""
        kind, args = self.get(ref)
        if kind != "AXIS2_PLACEMENT_3D":
            return None
        origin = self.point(refs(args[1])[0])
        z = self.point(refs(args[2])[0]) if len(args) > 2 and refs(args[2]) else [0.0, 0.0, 1.0]
        x = self.point(refs(args[3])[0]) if len(args) > 3 and refs(args[3]) else None
        return origin, unit(z), unit(x) if x else None


def loop_points(step, loop_ref):
    """Points that span an EDGE_LOOP (its vertices, a circle's or an
    ellipse's extremes, a spline's control points) and whether the loop has
    a curved edge."""
    kind, args = step.get(loop_ref)
    if kind != "EDGE_LOOP":
        return [], False
    points, curved = [], False
    for oriented in refs(args[1]):
        okind, oargs = step.get(oriented)
        if okind != "ORIENTED_EDGE":
            continue
        ekind, eargs = step.get(refs(oargs[3])[0])
        if ekind != "EDGE_CURVE":
            continue
        for v in refs(eargs[1])[:1] + refs(eargs[2])[:1]:
            p = step.vertex(v)
            if p:
                points.append(p)
        ckind, cargs = step.get(refs(eargs[3])[0]) if refs(eargs[3]) else ("", [])
        if ckind == "LINE":
            continue
        curved = True
        if ckind in ("CIRCLE", "ELLIPSE"):
            placed = step.placement(refs(cargs[1])[0])
            if not placed:
                continue
            centre, z, x = placed
            x = x or square_to(z)
            y = cross(z, x)
            radii = numbers(cargs[2])[:1] + (numbers(cargs[3])[:1] if ckind == "ELLIPSE" else [])
            a, b = radii[0], radii[-1]
            for s in (-1.0, 1.0):
                points.append(add(centre, scale(x, s * a)))
                points.append(add(centre, scale(y, s * b)))
        elif ckind.startswith("B_SPLINE_CURVE"):
            for p in refs(cargs[2]):
                q = step.point(p)
                if q:
                    points.append(q)
    return points, curved


def step_loops(path):
    """The inner loops of the flat faces of a STEP file: each with its
    face's plane (a point on it and its normal out of the material), the
    points that span it and whether it has a curved edge. True as the
    second value when the file places its solids by transformations."""
    step = Step(path)
    factor = 1000.0 if step.metres else 1.0
    loops = []
    for kind, args in step.entities.values():
        if kind != "ADVANCED_FACE" or len(args) < 4:
            continue
        surface = refs(args[2])
        skind, sargs = step.get(surface[0]) if surface else ("", [])
        if skind != "PLANE":
            continue
        placed = step.placement(refs(sargs[1])[0])
        if not placed:
            continue
        origin, normal, _ = placed
        if args[3].strip() == ".F.":
            normal = scale(normal, -1.0)
        bounds = []
        for bound in refs(args[1]):
            bkind, bargs = step.get(bound)
            if bkind not in ("FACE_BOUND", "FACE_OUTER_BOUND"):
                continue
            points, curved = loop_points(step, refs(bargs[1])[0])
            bounds.append((bkind, points, curved))
        outer = [i for i, b in enumerate(bounds) if b[0] == "FACE_OUTER_BOUND"]
        if not outer and bounds:
            # No outer bound named: the loop that reaches furthest.
            def reach(points):
                return max((norm(sub(p, q)) for p in points for q in points), default=0.0)
            outer = [max(range(len(bounds)), key=lambda i: reach(bounds[i][1]))]
        for i, (_, points, curved) in enumerate(bounds):
            if not points:
                continue
            loops.append({"plane": (scale(origin, factor), normal), "outer": i in outer,
                          "points": [scale(p, factor) for p in points], "curved": curved})
    return loops, step.transformed


# ---------------------------------------------------------------------
# A connector entry's holes and hole frames.

def face_frames(entry):
    """The connector's frames its fasteners go on (`fasteners[].frame`) that
    lie on a slot (a face frame, or one that mates with a slot), by name:
    (origin, z, x). A frame on a profile's end (a cube connector's) keeps
    its screw on its frame, into the end's bore."""
    listed = {f["name"]: f for f in entry.get("frames") or [] if isinstance(f, dict) and "origin" in f}
    connector = ((entry.get("build") or {}).get("connector") or {})
    to = {m.get("frame"): m.get("to") for m in connector.get("mates") or []}
    out = {}
    for fastener in connector.get("fasteners") or []:
        name = fastener.get("frame")
        frame = listed.get(name)
        if not frame or name in out:
            continue
        if to.get(name, "slot" if frame.get("kind") == "face" else "") != "slot":
            continue
        z = unit([float(v) for v in frame["z"]])
        x = unit([float(v) for v in frame.get("x", [1, 0, 0] if abs(z[2]) > 0.9 else [0, 0, 1])])
        out[name] = ([float(v) for v in frame["origin"]], z, x)
    return out


def overlap(a, b, margin=0.1):
    """Whether two extents ((u0, u1), (v0, v1)) share an area."""
    return all(min(a[k][1], b[k][1]) - max(a[k][0], b[k][0]) > margin for k in (0, 1))


def face_holes(loops, origin, z, x):
    """The through holes of the face at `origin` (z out of the connector,
    x along it): each {"centre", "diameter", "length", "along"} on the
    face's plane."""
    y = cross(z, x)
    candidates = []
    for loop in loops:
        point, normal = loop["plane"]
        if loop.get("outer") or abs(abs(dot(normal, z)) - 1) > 1e-6:
            continue
        offset = dot(sub(point, origin), z)
        if offset > ON_PLANE or offset < -BEHIND:
            continue
        us = [dot(sub(p, origin), x) for p in loop["points"]]
        vs = [dot(sub(p, origin), y) for p in loop["points"]]
        extent = ((min(us), max(us)), (min(vs), max(vs)))
        du, dv = extent[0][1] - extent[0][0], extent[1][1] - extent[1][0]
        candidates.append((min(du, dv), du * dv, extent, offset))
    candidates.sort(key=lambda c: (c[0], c[1]))
    bores = []
    for width, _, extent, offset in candidates:
        touched = [b for b in bores if overlap(b["extent"], extent)]
        for b in touched:
            b["planes"].add(round(offset, 3))
        if not touched and SMALLEST - 1e-6 <= width <= LARGEST + 1e-6:
            bores.append({"extent": extent, "planes": {round(offset, 3)}})
    holes = []
    for b in bores:
        # A hole goes through: its loops lie on two planes, or it is seen
        # from behind only (its side on the face opens into a recess). A
        # loop on the face alone is a recess's or a groove's.
        behind = all(p < -ON_PLANE for p in b["planes"])
        if len(b["planes"]) < 2 and not behind:
            continue
        (u0, u1), (v0, v1) = b["extent"]
        du, dv = u1 - u0, v1 - v0
        centre = add(origin, add(scale(x, (u0 + u1) / 2), scale(y, (v0 + v1) / 2)))
        along = None
        if abs(du - dv) > 1e-2:
            along = x if du > dv else y
        holes.append({"centre": centre, "diameter": min(du, dv), "length": max(du, dv), "along": along})
    return holes


def entry_holes(entry, loops):
    """The holes of each face frame of the connector: {face: [holes]}; a
    hole of two coplanar face frames is the nearer one's."""
    faces = face_frames(entry)
    found = {face: face_holes(loops, *frame) for face, frame in faces.items()}
    for face, holes in found.items():
        origin = faces[face][0]
        keep = []
        for hole in holes:
            mine = norm(sub(hole["centre"], origin))
            nearer = any(other != face and norm(sub(faces[other][0], hole["centre"])) < mine - 1e-9
                         and any(norm(sub(h["centre"], hole["centre"])) < 1e-3 for h in found[other])
                         for other in found)
            if not nearer:
                keep.append(hole)
        found[face] = keep
    # Two at the same distance: the first face keeps it.
    seen = []
    for face in faces:
        unique = []
        for hole in found[face]:
            if not any(norm(sub(hole["centre"], c)) < 1e-3 for c in seen):
                unique.append(hole)
                seen.append(hole["centre"])
        found[face] = unique
    return found


def mm_text(value):
    text = f"{value:.3f}".rstrip("0").rstrip(".")
    return f"{text} mm"


def rounded(values):
    """Coordinates to 0.1 µm, whole ones as integers (as the group files
    write theirs)."""
    out = []
    for v in values:
        r = round(v, 4) + 0.0
        out.append(int(round(r)) if abs(r - round(r)) < 1e-9 else r)
    return out


def hole_frames(entry, loops):
    """The hole frames of each face frame of the connector: {face: [frame
    entries]}, each as the group file lists it, numbered along the face
    frame's x, then its y."""
    faces = face_frames(entry)
    out = {}
    for face, holes in entry_holes(entry, loops).items():
        origin, z, x = faces[face]
        y = cross(z, x)
        holes.sort(key=lambda h: (round(dot(sub(h["centre"], origin), x), 3),
                                  round(dot(sub(h["centre"], origin), y), 3)))
        frames = []
        for n, hole in enumerate(holes, 1):
            along = hole["along"]
            hx = x if along is None else (along if dot(along, x) >= -1e-9 else scale(along, -1.0))
            if dot(hx, x) < -1e-9 or (abs(dot(hx, x)) < 1e-9 and dot(hx, y) < 0):
                hx = scale(hx, -1.0)
            frame = {"name": f"{face}_hole_{n}", "origin": rounded(hole["centre"]), "z": rounded(z),
                     "x": rounded(hx), "kind": "hole", "diameter": mm_text(hole["diameter"])}
            if hole["length"] - hole["diameter"] > 1e-2:
                frame["length"] = mm_text(hole["length"])
            frames.append(frame)
        out[face] = frames
    return out


def off_holes(entry, loops):
    """The hole frames the entry lists that lie on none of its faces'
    holes: (name, how far the nearest hole's centre is in mm, or None)."""
    holes = [h for hs in entry_holes(entry, loops).values() for h in hs]
    out = []
    for frame in entry.get("frames") or []:
        if not isinstance(frame, dict) or frame.get("kind") != "hole" or "origin" not in frame:
            continue
        origin = [float(v) for v in frame["origin"]]
        nearest = min((norm(sub(h["centre"], origin)) for h in holes), default=None)
        if nearest is None or nearest > ON_HOLE:
            out.append((frame["name"], nearest))
    return out


def apply(entry, frames):
    """Writes the hole frames into the entry: its `frames` and
    `build.frames` keep their other frames, the hole frames after them; each
    `fasteners[]` entry lists its face's in `frames`."""
    def stale(f):
        return isinstance(f, dict) and f.get("kind") == "hole" and f.get("name", "").split("_hole_")[0] in frames

    entry["frames"] = [f for f in entry.get("frames") or [] if not stale(f)] + \
        [f for fs in frames.values() for f in fs]
    build = entry.setdefault("build", {})
    listed = [f for f in build.get("frames") or [] if not stale(f)]
    for fs in frames.values():
        for f in fs:
            listed.append({k: f[k] for k in ("name", "kind", "diameter", "length") if k in f})
    build["frames"] = listed
    for fastener in (build.get("connector") or {}).get("fasteners") or []:
        face = fastener.get("frame")
        if face in frames:
            if frames[face]:
                fastener["frames"] = [f["name"] for f in frames[face]]
            else:
                fastener.pop("frames", None)


# ---------------------------------------------------------------------
# The group files.

def group_entries(data):
    return data if isinstance(data, list) else data.get("parts") or []


def slot_connector(entry):
    """Whether an entry is a slot connector with fasteners (not a timber
    one, whose fasteners name their hole frames themselves)."""
    connector = (entry.get("build") or {}).get("connector")
    return bool(connector and connector.get("fasteners") and connector.get("placement") != "outer")


def connectors(groups, only):
    for path in sorted(glob.glob(os.path.join(groups, "*.json"))):
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
        for entry in group_entries(data):
            if not isinstance(entry, dict) or not slot_connector(entry):
                continue
            if only and entry.get("id") not in only:
                continue
            yield path, entry


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def entry_text(entry, indent):
    """An entry as the group files write theirs: a field a line, the build
    block's and the connector block's fields a line each, frames and
    fasteners one a line."""
    def block(value, pad, lists, objects):
        keys = list(value.keys())
        lines = ["{"]
        for i, key in enumerate(keys):
            comma = "," if i < len(keys) - 1 else ""
            item = value[key]
            if key in lists and isinstance(item, list) and item:
                inner = (",\n" + pad + "    ").join(compact(v) for v in item)
                lines.append(f'{pad}  "{key}": [\n{pad}    {inner}\n{pad}  ]{comma}')
            elif key in objects and isinstance(item, dict):
                lines.append(f'{pad}  "{key}": ' + block(item, pad + "  ", *objects[key]) + comma)
            else:
                lines.append(f'{pad}  "{key}": {compact(item)}{comma}')
        lines.append(pad + "}")
        return "\n".join(lines)

    connector = ({"fasteners", "machining"}, {})
    build = ({"frames"}, {"connector": connector})
    return block(entry, " " * indent, {"frames"}, {"build": build})


def replace_entry(text, entry_id, new_entry):
    """The group file's text with the entry of this id rewritten; the other
    entries stay as written."""
    match = re.search(r'"id"\s*:\s*"' + re.escape(entry_id) + '"', text)
    if not match:
        raise ValueError(f"{entry_id} is not in the file")
    start = text.rfind("{", 0, match.start())
    depth, i, quoted = 0, start, False
    while i < len(text):
        ch = text[i]
        if quoted:
            if ch == "\\":
                i += 1
            elif ch == '"':
                quoted = False
        elif ch == '"':
            quoted = True
        elif ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                break
        i += 1
    line_start = text.rfind("\n", 0, start) + 1
    indent = start - line_start
    return text[:start] + entry_text(new_entry, indent) + text[i + 1:]


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--source", required=True, help="the folder of the supplier's files")
    parser.add_argument("--groups", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "profiles"))
    parser.add_argument("--only", default="", help="ids, comma separated")
    parser.add_argument("--write", action="store_true", help="write the hole frames into the group files")
    args = parser.parse_args()
    only = {i for i in args.only.split(",") if i}
    texts = {}
    for path, entry in connectors(args.groups, only):
        source = entry.get("source")
        if entry.get("make") != "solid" or not source:
            print(f"{entry['id']}: made from dimensions; its holes are not modelled, its fasteners stay on "
                  "their face frames")
            continue
        full = os.path.join(args.source, source)
        if not os.path.isfile(full):
            print(f"{entry['id']}: the source {source} is not in --source")
            continue
        if entry.get("place"):
            print(f"{entry['id']}: placed by `place`; its holes are not read")
            continue
        loops, transformed = step_loops(full)
        if transformed:
            print(f"{entry['id']}: the source places its solids by transformations; its holes are not read")
            continue
        frames = hole_frames(entry, loops)
        summary = "; ".join(f"{face}: " + (", ".join(
            "(" + ", ".join(f"{v:g}" for v in f["origin"]) + ") " + f["diameter"]
            + (f" x {f['length']}" if "length" in f else "") for f in fs) or "no holes")
            for face, fs in frames.items())
        print(f"{entry['id']}: {summary}")
        if args.write and any(frames.values()):
            apply(entry, frames)
            if path not in texts:
                with open(path, encoding="utf-8") as f:
                    texts[path] = f.read()
            texts[path] = replace_entry(texts[path], entry["id"], entry)
    for path, text in texts.items():
        json.loads(text)
        with open(path, "w", encoding="utf-8") as f:
            f.write(text)
        print(f"wrote {path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
