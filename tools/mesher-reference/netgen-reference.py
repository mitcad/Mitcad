#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The stored reference meshes of the analysis mesher (mitcad#1335 section
16, criterion 2 of section 15; mitcad#3881): the reference mesher, a development tool
only (LGPL-2.1, never linked into MitCad, never packaged; section 3), meshes
each body of a list at its element size once, and on request again, and its
meshes' statistics are written as JSON for the private test files. The
ctest cli.mesher_reference holds MitCad's analysis mesher to them
(core/model/src/simulation/reference.rs).

Run it where the reference mesher's Python package is installed (pip's name for
it is netgen-mesher; in a virtual environment of its own):

    python3 -I tools/mesher-reference/netgen-reference.py [--cli <mitcad-cli>] <list.tsv> <out folder>

The list has one body per line, separated by tabs: its name, its STEP file
(relative to the list's folder) and the element size in mm; an optional
fourth column names the body for a STEP with several. Lines starting with
'#' are comments. The out folder gets the STEP files copied by their names,
one <name>.json per body, its mesh as <name>.mesh.json and index.json
listing them with each file's SHA-256: that folder, without the *.mesh.json
files, is what goes into the private test files (MITCAD_MESHER_REFERENCE
points at it), and index.json's SHA-256 is written in mitcad#1335. The meshes
are read here alone, to solve on them, and by no test; index.json says so as
"not_stored" (mitcad#7358).

With --cli (mitcad#5180, the rest of criterion 2), MitCad's command line
solves the agreed static study on the reference mesh with MitCad's own solver
(the simulation_mesh_body query with reference_mesh, the body imported from
the same STEP file) and the answer's displacements and stresses at the
agreed points are written as <name>.results.json: the finite element
results MitCad's own meshes are held to. A body the study cannot be solved on
(one that lies flat on no side of its box) keeps its mesh and statistics; why
it has no results stands in index.json as "no_results" and is printed again at
the end (mitcad#7318).

When the study has changed and the meshes have not, solve on them again
(mitcad#7358; the reference mesher is not needed, any Python 3 runs it):

    python3 -I tools/mesher-reference/netgen-reference.py --again <mitcad-cli> <out folder> [name ...]

The folder is one the tool wrote, with its *.mesh.json files. The results of
every body, or of those named, are written anew, and index.json with them;
everything else stays as it is.

Each <name>.json: the tool and its version, the STEP file and its SHA-256,
the element size, the element and node counts, the faces of the body and
how many of them the mesh has triangles on, the mesh's volume and the
body's, and the elements' quality on their corners (the smallest and
largest dihedral angle in degrees; the radius ratio, three times the
inscribed sphere's radius over the circumscribed one's, at its lowest and
on average, and how many elements fall in [0, 0.1), [0.1, 0.2), ... [0.9,
1]), the same measures MitCad's mesher reports.

Each <name>.mesh.json: the reference mesh of the body, its "nodes" (mm) and its
"tets", each the 0-based indices of its four corners followed, when the mesher
made the mesh second order, by its six mid-edge nodes (MitCad matches each
mid-edge node to its edge by where it lies, so the mesher's order of them does
not matter).
"""

import hashlib
import json
import math
import os
import shutil
import subprocess
import sys
import time


# What index.json says of the meshes, which stay out of the stored set.
NOT_STORED = {
    "files": "*.mesh.json",
    "why": "left out of the stored set: only netgen-reference.py reads them, no test does",
}


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def norm(a):
    return math.sqrt(dot(a, a))


def tet_quality(p):
    """The signed volume, the dihedral angles (degrees) and the radius
    ratio of a tetrahedron on its four corners."""
    volume = dot(sub(p[1], p[0]), cross(sub(p[2], p[0]), sub(p[3], p[0]))) / 6.0
    faces = [(1, 2, 3), (0, 3, 2), (0, 1, 3), (0, 2, 1)]
    normals = []
    area = 0.0
    for a, b, c in faces:
        n = cross(sub(p[b], p[a]), sub(p[c], p[a]))
        length = norm(n)
        area += 0.5 * length
        normals.append(tuple(v / length for v in n) if length > 0 else (0.0, 0.0, 0.0))
    angles = []
    for i in range(4):
        for j in range(i + 1, 4):
            cosine = -dot(normals[i], normals[j])
            angles.append(math.degrees(math.acos(max(-1.0, min(1.0, cosine)))))
    # The inscribed radius 3V/A; the circumscribed one from the corners.
    inscribed = 3.0 * abs(volume) / area if area > 0 else 0.0
    a, b, c = sub(p[1], p[0]), sub(p[2], p[0]), sub(p[3], p[0])
    denominator = 2.0 * dot(a, cross(b, c))
    if denominator == 0.0:
        return volume, angles, 0.0
    centre = tuple(
        (dot(a, a) * cross(b, c)[k] + dot(b, b) * cross(c, a)[k] + dot(c, c) * cross(a, b)[k]) / denominator
        for k in range(3))
    circumscribed = norm(centre)
    ratio = 3.0 * inscribed / circumscribed if circumscribed > 0 else 0.0
    return volume, angles, min(1.0, ratio)


def stored_mesh(mesh):
    """The mesh as <name>.mesh.json keeps it: its nodes and its tets (four
    corners, then six mid-edge nodes when the mesher makes it second order;
    the statistics above are of the corners, taken before)."""
    try:
        mesh.SecondOrder()
    except (AttributeError, RuntimeError):
        pass
    nodes = [list(p.p) for p in mesh.Points()]
    tets = []
    for element in mesh.Elements3D():
        corners = [v.nr - 1 for v in list(element.vertices)[:4]]
        every = [p.nr - 1 for p in list(getattr(element, "points", None) or [])]
        mids = [p for p in every if p not in corners]
        tets.append(corners + mids if len(mids) == 6 else corners)
    return {"nodes": nodes, "tets": tets}


def solved_on(cli, work, step, size, body, mesh_file):
    """MitCad's solve of the agreed static study on the stored mesh (the
    simulation_mesh_body query with reference_mesh): the reference_results
    of its answer and None, or None and why it was not solved."""
    script = os.path.join(work, "import.json")
    query = os.path.join(work, "query.json")
    answer = os.path.join(work, "answer.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"cmd": "import_file", "path": os.path.abspath(step), "wrap": False}], f)
    asked = {"query": "simulation_mesh_body", "mesh": {"max_size": size},
             "reference_mesh": os.path.abspath(mesh_file)}
    if body is not None:
        asked["body"] = body
    with open(query, "w", encoding="utf-8") as f:
        json.dump(asked, f)
    ran = subprocess.run([cli, "run", script, "--query", query, answer],
                         capture_output=True, text=True, errors="replace")
    if ran.returncode != 0:
        said = " ".join((ran.stderr.strip() or ran.stdout.strip()).split())
        return None, said or f"the command line ended with {ran.returncode}"
    with open(answer, encoding="utf-8") as f:
        return json.load(f)["reference_results"], None


def mesh_body(step, size, body):
    from netgen.occ import OCCGeometry
    import netgen

    geometry = OCCGeometry(step)
    shape = geometry.shape
    solids = list(shape.solids)
    # The reference must be the body MitCad meshes: the simulation_mesh_body
    # query meshes one body, the named one or the file's only one, so a
    # missing name or several solids without one stop the run instead of
    # meshing some other shape.
    if body is not None:
        named = [s for s in solids if getattr(s, "name", None) == body]
        if len(named) != 1:
            raise SystemExit(f"{step}: {len(named)} solids are named {body!r}, not one")
        geometry = OCCGeometry(named[0])
        shape = named[0]
    elif len(solids) != 1:
        raise SystemExit(f"{step} has {len(solids)} solids: name the body in the list's fourth column")
    started = time.monotonic()
    mesh = geometry.GenerateMesh(maxh=size)
    seconds = time.monotonic() - started
    points = [tuple(p.p) for p in mesh.Points()]
    elements = 0
    volume = 0.0
    lowest = 180.0
    highest = 0.0
    ratios = []
    bins = [0] * 10
    for element in mesh.Elements3D():
        corners = [points[v.nr - 1] for v in element.vertices[:4]]
        signed, angles, ratio = tet_quality(corners)
        elements += 1
        volume += abs(signed)
        lowest = min(lowest, min(angles))
        highest = max(highest, max(angles))
        ratios.append(ratio)
        bins[min(9, int(ratio * 10.0))] += 1
    faces_meshed = len({element.index for element in mesh.Elements2D()})
    try:
        body_volume = shape.mass
    except AttributeError:
        body_volume = None
    stored = stored_mesh(mesh)
    return stored, {
        "tool": "netgen",
        "version": getattr(netgen, "__version__", "unknown"),
        "max_size": size,
        "elements": elements,
        "nodes": len(points),
        "faces": len(list(shape.faces)),
        "faces_meshed": faces_meshed,
        "volume": volume,
        "body_volume": body_volume,
        "quality": {
            "min_dihedral": lowest,
            "max_dihedral": highest,
            "min_radius_ratio": min(ratios) if ratios else 0.0,
            "mean_radius_ratio": sum(ratios) / len(ratios) if ratios else 0.0,
            "radius_ratios": bins,
        },
        "seconds": seconds,
    }


def solve_case(cli, out, case):
    """Writes the finite element results of the body `case` of index.json on
    its stored mesh (mitcad#5180) and names them in it; or says there why it
    has none. Returns that, or None."""
    for key in ("results", "results_sha256", "no_results"):
        case.pop(key, None)
    work = os.path.join(out, "work")
    os.makedirs(work, exist_ok=True)
    solved, why = solved_on(cli, work, os.path.join(out, case["step"]), case["max_size"],
                            case.get("body"), os.path.join(out, case["mesh"]))
    if solved is None:
        case["no_results"] = why
        return why
    results = os.path.join(out, case["name"] + ".results.json")
    write_json(results, solved)
    case.update({"results": case["name"] + ".results.json", "results_sha256": sha256(results)})
    return None


def print_unsolved(cases):
    unsolved = [f"{case['name']}: {case['no_results']}" for case in cases if "no_results" in case]
    print(f"finite element results of {len(cases) - len(unsolved)} of {len(cases)} bodies")
    for line in unsolved:
        print(f"  no results: {line}")


def solve_again(cli, out, names):
    """The --again run: the results on the meshes the folder holds."""
    index = os.path.join(out, "index.json")
    with open(index, encoding="utf-8") as f:
        written = json.load(f)
    unknown = set(names) - {case["name"] for case in written["cases"]}
    if unknown:
        raise SystemExit(f"index.json has no body {', '.join(sorted(unknown))}")
    chosen = [case for case in written["cases"] if not names or case["name"] in names]
    # Every mesh is looked at before the first result is written over.
    for case in chosen:
        for file, expected in ((case["step"], case["sha256"]), (case["mesh"], case["mesh_sha256"])):
            path = os.path.join(out, file)
            if not os.path.exists(path) or sha256(path) != expected:
                raise SystemExit(f"{path} is missing or not the file index.json names")
    for case in chosen:
        why = solve_case(cli, out, case)
        print(f"{case['name']}: " + (f"no results: {why}" if why else "solved"), flush=True)
    written["not_stored"] = NOT_STORED
    write_json(index, written)
    print_unsolved(written["cases"])
    print(f"index.json SHA-256 {sha256(index)}")
    return 0


def write_json(path, value):
    with open(path, "w", encoding="utf-8") as g:
        json.dump(value, g, indent=1, sort_keys=True)
        g.write("\n")


def main(argv):
    if len(argv) >= 4 and argv[1] == "--again":
        return solve_again(argv[2], argv[3], argv[4:])
    cli = None
    if len(argv) == 5 and argv[1] == "--cli":
        cli = argv[2]
        argv = [argv[0]] + argv[3:]
    if len(argv) != 3:
        print(__doc__)
        return 2
    listing, out = argv[1], argv[2]
    base = os.path.dirname(os.path.abspath(listing))
    os.makedirs(out, exist_ok=True)
    cases = []
    with open(listing, encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\n")
            if not line.strip() or line.startswith("#"):
                continue
            cells = line.split("\t")
            name, step, size = cells[0], cells[1], float(cells[2])
            body = cells[3] if len(cells) > 3 and cells[3] else None
            source = os.path.join(base, step)
            stored = os.path.basename(step)
            shutil.copyfile(source, os.path.join(out, stored))
            mesh, result = mesh_body(source, size, body)
            result.update({"name": name, "step": stored, "sha256": sha256(source)})
            if body is not None:
                result["body"] = body
            written = os.path.join(out, name + ".json")
            write_json(written, result)
            mesh_file = os.path.join(out, name + ".mesh.json")
            with open(mesh_file, "w", encoding="utf-8") as g:
                json.dump(mesh, g)
                g.write("\n")
            case = {"name": name, "step": stored, "sha256": result["sha256"], "max_size": size,
                    "result": name + ".json", "result_sha256": sha256(written),
                    "mesh": name + ".mesh.json", "mesh_sha256": sha256(mesh_file)}
            if body is not None:
                case["body"] = body
            # The finite element results on the reference mesh (mitcad#5180).
            if cli is not None:
                solve_case(cli, out, case)
            cases.append(case)
            print(f"{name}: {result['elements']} elements, worst radius ratio "
                  f"{result['quality']['min_radius_ratio']:.3f}, {result['faces_meshed']} of "
                  f"{result['faces']} faces meshed")
    if cli is not None:
        print_unsolved(cases)
    index = os.path.join(out, "index.json")
    write_json(index, {"tool": "netgen", "cases": cases, "not_stored": NOT_STORED})
    print(f"index.json SHA-256 {sha256(index)}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
