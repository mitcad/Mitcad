# SPDX-License-Identifier: MIT
"""The reported four-plate two-extruder design (mitcad#5785, mitcad#6443), exported
fresh and sliced by Bambu Studio's command line, the 3MF not edited.

A diagnosis script run by hand where the slicer is installed, not a ctest:
no check machine has the slicer, and a run takes up to 45 minutes. The
written project's settings are checked in every check without the slicer
(a_two_extruder_project_names_its_bed_surface_filaments_and_variants in
core.model.print, and h2d-project-settings-reported-test.py). The slicer
must have been started once on the account, so that its data folder holds
its printer presets, which the export looks the printer up in.

The design (saved with MitCad 0.93.0, the one of
h2d-project-settings-reported-test.py): four plates of seven bodies in two
colours of one PETG material for a printer of two extruders. Its direct
export did not slice in the slicer's command line (exit -61: no bed
surface, the cool plate taken, on which the material has no bed
temperature); with only the bed surface added every plate sliced with
nozzle errors. The reported version, 02.09.02.65, no longer reads
`nozzle_type` (dropped since 02.08.04, from its presets too), so that key
was not their cause there. Without `filament_self_index` it takes one
entry, 1, finds no values for the second filament and says "could not
found extruder_type ..., nozzle_volume_type ..., filament_index 2" on
every plate; the export writes the key now.

A fresh export (`"plates": "one_file"`) is sliced with
`--slice 0 --outputdir <work> --export-3mf sliced.3mf`; then:

- the slicer exits with 0, and its result (`result.json`, when it writes
  one) has return code 0 and no warning or error that names the nozzle or
  its hardness; its output has none of its nozzle errors;
- each object it lists for a plate there (`sliced_plates`) lies where the
  export placed it and has its size (the bounds of the export's meshes,
  on the plates' common grid);
- the sliced 3MF has the G-code of the four plates;
- each plate's slicing record (`Metadata/plate_<n>.json`, when there) is
  on the bed surface the export names, prints the plate's objects of the
  export (as many, by name) inside the printer's printable area, and its
  filaments are those of the plate's objects (by colour);
- `Metadata/slice_info.config` (when there) lists for each plate the
  filaments of its objects, each on an extruder the printer has
  (`filament_maps`; the export leaves the choice to the slicer), and
  nozzles of the export's diameter and volume type;
- the slicer is the reported version (checked last, so that another
  version's run still shows the rest).

Each plate's records are printed on a line of their own. What the slicer
does not record is not checked (a note says what was left out). The bed
surface, nozzle, filament and placement checks need no picture: the
records are the slicer's own, their fields as 02.09.02.65 writes them.

The slicer: MITCAD_BAMBU_STUDIO (its executable), else on Windows
`C:\\Program Files\\Bambu Studio\\bambu-studio.exe`. The design: in
`h2d-3mf-project-settings-0930/` (or `ticket-5785/`) under
MITCAD_MITCAD_REPORTED, found by its content id. Skipped without either.

  python3 h2d-project-slice-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import xml.etree.ElementTree as ElementTree
import zipfile

import test_time_scale

DESIGN = "cd3c9703"  # the saved design with the updated profiles
FOLDERS = ["h2d-3mf-project-settings-0930", "ticket-5785"]
SKIP = "h2d project slice reported: skipped"
EXPORT_TIMEOUT = test_time_scale.limit(900)
SLICE_TIMEOUT = test_time_scale.limit(1800)
PLATES = 4
REPORTED_VERSION = "02.09.02.65"
WINDOWS_SLICER = r"C:\Program Files\Bambu Studio\bambu-studio.exe"
# The project's bed surface (curr_bed_type) as a plate's slicing record
# names it.
SURFACES = {
    "Cool Plate": "cool_plate",
    "Engineering Plate": "eng_plate",
    "High Temp Plate": "hot_plate",
    "Textured PEI Plate": "textured_plate",
    "Supertack Plate": "supertack_plate",
}
# Words of the slicer's nozzle messages: the hardness check
# ("the_actual_nozzle_hrc_smaller_than_the_required_nozzle_hrc", "The
# nozzle hardness required by the filament is higher ...") and the nozzle
# type ("The nozzle type is not set").
NOZZLE_WORDS = ["nozzle", "hrc", "hardness"]
# The same in the slicer's printed output, which may name settings
# (`required_nozzle_HRC`) without a fault: only the messages' own words
# (as the slicer spells them): no values for an extruder's or a filament's
# nozzle, no nozzle volume type, a filament without a nozzle.
OUTPUT_NOZZLE_WORDS = ["hrc_smaller", "hardness", "nozzle type is not set",
                       "could not found extruder_type", "could not found group_nozzle_info",
                       "nozzle_volume_type not found", "nozzle assignment error"]
# Millimetres a plate's object may reach past the printable area (the
# record's rounding).
AREA_TOLERANCE = 0.5
# Millimetres an object may lie off its place in the export, or differ in
# size (the file's rounding).
PLACE_TOLERANCE = 0.05


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design():
    """The design's bytes, or None."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    if not reported:
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED is not set)")
        return None
    for folder in FOLDERS:
        path = os.path.join(reported, folder)
        if not os.path.isdir(path):
            continue
        for name in sorted(os.listdir(path)):
            file = os.path.join(path, name)
            if not (name.lower().endswith(".mitcad") and os.path.isfile(file)):
                continue
            with open(file, "rb") as f:
                data = f.read()
            if content_id(data) == DESIGN:
                return data
    print(f"{SKIP} (no design {DESIGN} in {', '.join(FOLDERS)})")
    return None


def find_slicer():
    """Bambu Studio's executable, or None."""
    given = os.environ.get("MITCAD_BAMBU_STUDIO", "")
    if given:
        if os.path.isfile(given):
            return given
        print(f"{SKIP} (MITCAD_BAMBU_STUDIO is no file)")
        return None
    if os.name == "nt" and os.path.isfile(WINDOWS_SLICER):
        return WINDOWS_SLICER
    print(f"{SKIP} (no Bambu Studio: set MITCAD_BAMBU_STUDIO)")
    return None


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def signed(code):
    """A process's exit code as the slicer returns it (Windows gives a
    negative code as an unsigned 32-bit one)."""
    return code - (1 << 32) if code >= (1 << 31) else code


def run(command, timeout, what):
    try:
        done = subprocess.run(command, capture_output=True, timeout=timeout, check=False)
    except subprocess.TimeoutExpired:
        sys.exit(f"FAIL: {what} timed out")
    out = done.stdout.decode(errors="replace") + done.stderr.decode(errors="replace")
    return signed(done.returncode), out


def strings_under(value, path=""):
    """(path, text) of every text in a JSON value."""
    if isinstance(value, dict):
        for key, item in value.items():
            yield from strings_under(item, f"{path}/{key}")
    elif isinstance(value, list):
        for item in value:
            yield from strings_under(item, path)
    elif isinstance(value, str):
        yield path, value


def nozzle_said(text):
    lower = text.lower()
    return any(word in lower for word in NOZZLE_WORDS)


def export_plates(settings_xml):
    """Each plate's object ids, and each object's name and filament slot,
    from the export's model_settings.config."""
    root = ElementTree.fromstring(settings_xml)
    objects = {}
    for obj in root.findall("object"):
        meta = {m.get("key"): m.get("value") for m in obj.findall("metadata")}
        objects[obj.get("id")] = (meta.get("name"), meta.get("extruder"))
    plates = []
    for plate in root.findall("plate"):
        ids = []
        for instance in plate.findall("model_instance"):
            for meta in instance.findall("metadata"):
                if meta.get("key") == "object_id":
                    ids.append(meta.get("value"))
        plates.append(ids)
    return plates, objects


def area_bounds(points):
    """The bounds (x0, y0, x1, y1) of a printable area's `XxY` points."""
    xs, ys = [], []
    for point in points:
        x, y = point.split("x")
        xs.append(float(x))
        ys.append(float(y))
    return min(xs), min(ys), max(xs), max(ys)


def local_name(element):
    return element.tag.rsplit("}", 1)[-1]


def matrix_of(element):
    """A 3MF transform (12 numbers, row vectors), or the identity."""
    text = element.get("transform")
    return [float(t) for t in text.split()] if text else [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]


def moved(points, m):
    return [(x * m[0] + y * m[3] + z * m[6] + m[9],
             x * m[1] + y * m[4] + z * m[7] + m[10],
             x * m[2] + y * m[5] + z * m[8] + m[11]) for x, y, z in points]


def export_places(model_xml):
    """Each build item's place in the export, by its object id: the bounds
    (x, y, width, depth) of its meshes as the item places them."""
    root = ElementTree.fromstring(model_xml)
    meshes, components = {}, {}
    for obj in root.iter():
        if local_name(obj) != "object":
            continue
        meshes[obj.get("id")] = [(float(v.get("x")), float(v.get("y")), float(v.get("z")))
                                 for v in obj.iter() if local_name(v) == "vertex"]
        components[obj.get("id")] = [(c.get("objectid"), matrix_of(c))
                                     for c in obj.iter() if local_name(c) == "component"]

    def points(object_id):
        found = list(meshes[object_id])
        for child, matrix in components[object_id]:
            found += moved(points(child), matrix)
        return found

    places = {}
    for item in root.iter():
        if local_name(item) != "item":
            continue
        at = moved(points(item.get("objectid")), matrix_of(item))
        x0, y0 = min(p[0] for p in at), min(p[1] for p in at)
        places[item.get("objectid")] = (x0, y0, max(p[0] for p in at) - x0,
                                        max(p[1] for p in at) - y0)
    return places


def check_places(n, sliced_objects, want):
    """Plate `n`'s objects in the slicer's result against `want`, the
    export's (name, x, y, width, depth) of each."""
    got = sorted((o.get("name"), o["bbox"]["x"], o["bbox"]["y"], o["bbox"]["width"],
                  o["bbox"]["depth"]) for o in sliced_objects)
    want = sorted(want)
    check([g[0] for g in got] == [w[0] for w in want],
          f"plate {n} sliced {len(got)} objects, the export has {len(want)} there (or others)")
    for g, w in zip(got, want):
        check(all(abs(a - b) <= PLACE_TOLERANCE for a, b in zip(g[1:], w[1:])),
              f"plate {n}: an object lies at ({g[1]:.2f}, {g[2]:.2f}), {g[3]:.2f} x {g[4]:.2f}; "
              f"the export places it at ({w[1]:.2f}, {w[2]:.2f}), {w[3]:.2f} x {w[4]:.2f}")


def check_nozzles(n, plate, meta, used, settings):
    """Plate `n`'s nozzle assignments in slice_info.config: the filaments
    `used` each on an extruder the printer has, the nozzles as the export's.
    Returns them as text, or None when the slicer records none."""
    diameters = [float(d) for d in settings["nozzle_diameter"]]
    volumes = settings.get("nozzle_volume_type", [])
    maps = (meta.get("filament_maps") or "").split()
    if not maps:
        return None
    said = []
    for slot in used:
        check(int(slot) <= len(maps), f"plate {n}: filament {slot} has no extruder ({maps})")
        extruder = int(maps[int(slot) - 1])
        check(1 <= extruder <= len(diameters),
              f"plate {n}: filament {slot} is on extruder {extruder} of {len(diameters)}")
        said.append(f"filament {slot} on extruder {extruder}")
    for nozzle in plate.findall("nozzle"):
        extruder = int(nozzle.get("extruder_id"))
        check(1 <= extruder <= len(diameters),
              f"plate {n}: a nozzle of extruder {extruder} of {len(diameters)}")
        diameter, volume = nozzle.get("nozzle_diameter"), nozzle.get("volume_type")
        check(abs(float(diameter) - diameters[extruder - 1]) < 1e-3,
              f"plate {n}: extruder {extruder} has a {diameter} mm nozzle, "
              f"the export's is {diameters[extruder - 1]}")
        if extruder <= len(volumes):
            check(volume == volumes[extruder - 1],
                  f"plate {n}: extruder {extruder}'s nozzle is {volume}, "
                  f"the export's is {volumes[extruder - 1]}")
        said.append(f"extruder {extruder}: {diameter} mm {volume}")
    return ", ".join(said)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    data = find_design()
    if data is None:
        return
    slicer = find_slicer()
    if slicer is None:
        return
    os.makedirs(args.work, exist_ok=True)
    design = os.path.join(args.work, "design.mitcad")
    with open(design, "wb") as f:
        f.write(data)
    exported = os.path.join(args.work, "plates.3mf")
    script = os.path.join(args.work, "export.json")
    steps = [{"cmd": "export", "path": exported, "format": "3mf", "plates": "one_file",
              "dialect": "bambu_studio"}]
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    code, out = run([args.cli, "run", script, "--open", design], EXPORT_TIMEOUT,
                    "the export of the plates")
    check(code == 0, f"the export failed ({code}): {out[-3000:]}")
    with zipfile.ZipFile(exported) as package:
        settings = json.loads(package.read("Metadata/project_settings.config"))
        plates, objects = export_plates(package.read("Metadata/model_settings.config"))
        places = export_places(package.read("3D/3dmodel.model"))
    check(len(plates) == PLATES, f"the export has {len(plates)} plates")
    # Colours as #rrggbb (a slicer may add the alpha).
    colours = [c.lower()[:7] for c in settings.get("filament_colour", [])]
    surface = settings.get("curr_bed_type")
    check(surface in SURFACES, f"the export's bed surface: {surface}")
    notes = []
    if "nozzle_type" not in settings:
        notes.append("no nozzle_type in the export (slicers before 02.08.04 read it)")

    # The slicer's run of every plate.
    sliced_dir = os.path.join(args.work, "sliced")
    os.makedirs(sliced_dir, exist_ok=True)
    code, out = run([slicer, "--slice", "0", "--outputdir", sliced_dir,
                     "--export-3mf", "sliced.3mf", exported], SLICE_TIMEOUT, "the slicing")
    with open(os.path.join(args.work, "slicer-output.txt"), "w", encoding="utf-8") as f:
        f.write(out)
    check(code == 0, f"the slicer exited with {code}: {out[-3000:]}")
    for line in out.splitlines():
        lower = line.lower()
        check(not any(words in lower for words in OUTPUT_NOZZLE_WORDS),
              f"the slicer's output names the nozzle: {line.strip()[:300]}")
    if not out.strip():
        notes.append("no output of the slicer: its nozzle errors are not checked there")
    result_path = os.path.join(sliced_dir, "result.json")
    if os.path.isfile(result_path):
        with open(result_path, encoding="utf-8") as f:
            result = json.load(f)
        check(result.get("return_code", 0) == 0,
              f"result.json's return code: {result.get('return_code')} "
              f"({result.get('error_string', '')})")
        for path, text in strings_under(result):
            lower = path.lower()
            if ("warn" in lower or "error" in lower or "msg" in lower) and nozzle_said(text):
                sys.exit(f"FAIL: the slicer reports at {path}: {text[:300]}")
        listed = {p.get("id"): p.get("objects") for p in result.get("sliced_plates", [])}
        for n in range(1, PLATES + 1):
            if not listed.get(n):
                notes.append(f"plate {n}: no objects in result.json")
                continue
            check_places(n, listed[n], [(objects[i][0], *places[i]) for i in plates[n - 1]])
    else:
        notes.append("no result.json")

    sliced = os.path.join(sliced_dir, "sliced.3mf")
    check(os.path.isfile(sliced), "the slicer wrote no sliced 3MF")
    with zipfile.ZipFile(sliced) as package:
        names = set(package.namelist())
        for n in range(1, PLATES + 1):
            check(f"Metadata/plate_{n}.gcode" in names, f"plate {n} has no G-code")
        records = {}
        for n in range(1, PLATES + 1):
            name = f"Metadata/plate_{n}.json"
            if name in names:
                records[n] = json.loads(package.read(name))
        slice_info = (package.read("Metadata/slice_info.config")
                      if "Metadata/slice_info.config" in names else None)
        sliced_settings = (json.loads(package.read("Metadata/project_settings.config"))
                           if "Metadata/project_settings.config" in names else settings)

    # Each plate: its bed surface, objects, their place and filaments.
    said = {n: [] for n in range(1, PLATES + 1)}
    area = area_bounds(sliced_settings.get("printable_area", settings["printable_area"]))
    for n in range(1, PLATES + 1):
        ids = plates[n - 1]
        want_names = sorted(objects[i][0] for i in ids)
        want_colours = sorted({colours[int(objects[i][1]) - 1] for i in ids})
        record = records.get(n)
        if record is None:
            notes.append(f"no record of plate {n}")
            continue
        if "bed_type" in record:
            check(record["bed_type"] == SURFACES[surface],
                  f"plate {n} sliced on {record['bed_type']}, the export names {surface}")
            said[n].append(f"bed surface {record['bed_type']}")
        else:
            notes.append(f"plate {n}: no bed_type")
        boxes = [o for o in record.get("bbox_objects", []) if o.get("name") in want_names]
        if "bbox_objects" in record:
            got_names = sorted(o.get("name") for o in boxes)
            check(got_names == want_names,
                  f"plate {n} sliced {len(got_names)} of the export's {len(want_names)} objects")
            for o in boxes:
                x0, y0, x1, y1 = o["bbox"]
                inside = (x0 >= area[0] - AREA_TOLERANCE and y0 >= area[1] - AREA_TOLERANCE
                          and x1 <= area[2] + AREA_TOLERANCE and y1 <= area[3] + AREA_TOLERANCE)
                check(inside, f"plate {n}: an object lies outside the printable area "
                              f"({x0:.1f}, {y0:.1f}) to ({x1:.1f}, {y1:.1f})")
                said[n].append(f"object ({x0:.1f}, {y0:.1f}) to ({x1:.1f}, {y1:.1f})")
        else:
            notes.append(f"plate {n}: no bbox_objects")
        if "filament_colors" in record:
            got = sorted({c.lower()[:7] for c in record["filament_colors"]})
            check(got == want_colours,
                  f"plate {n} prints with the colours {got}, its objects' are {want_colours}")
        else:
            notes.append(f"plate {n}: no filament_colors")

    version = None
    if slice_info is not None:
        root = ElementTree.fromstring(slice_info)
        for item in root.iter("header_item"):
            if item.get("key") == "X-BBL-Client-Version":
                version = item.get("value")
        for plate in root.findall("plate"):
            meta = {m.get("key"): m.get("value") for m in plate.findall("metadata")}
            index = meta.get("index")
            if not (index and index.isdigit() and 1 <= int(index) <= PLATES):
                continue
            ids = plates[int(index) - 1]
            want = sorted({objects[i][1] for i in ids})
            got = sorted({f.get("id") for f in plate.findall("filament")})
            if got:
                check(got == want, f"plate {index} lists the filaments {got}, "
                                   f"its objects print with {want}")
            nozzles = check_nozzles(int(index), plate, meta, want, settings)
            if nozzles is None:
                notes.append(f"plate {index}: no filament_maps")
            else:
                said[int(index)].append(nozzles)
            for warning in plate.findall("warning"):
                text = " ".join(f"{k}={v}" for k, v in warning.attrib.items())
                check(not nozzle_said(text), f"plate {index} warns: {text[:300]}")
    else:
        notes.append("no slice_info.config")

    print(f"h2d project slice reported: sliced by version {version}")
    for n, texts in said.items():
        print(f"h2d project slice reported: plate {n}: " + "; ".join(texts))
    if notes:
        print("h2d project slice reported: not recorded: " + "; ".join(notes))
    check(version == REPORTED_VERSION,
          f"sliced by version {version}, the reported one is {REPORTED_VERSION}")
    print("h2d project slice reported: ok")


if __name__ == "__main__":
    main()
