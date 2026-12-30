# SPDX-License-Identifier: MIT
"""The parts library's connections (mitcad#7472) as its group files list
them, read by tools/libraries/make-profile-library.py's own check without
mitcad-cli:

1. every connection has a source, no field the format does not have, and
   fits at least one profile of the group files;
2. every part and screw it names is a part of the library in the row it
   names;
3. a profile sold with a thread in its cores lists a core bore for each,
   so that connections are offered for it;
4. a misspelled field and a missing source are refused.

    python3 library-connections-test.py --libraries <tools/libraries>
"""

import argparse
import copy
import importlib.util
import os
import sys

FAILURES = []


def check(condition, text):
    if not condition:
        FAILURES.append(text)


def load(libraries, name):
    path = os.path.join(libraries, f"{name}.py")
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--libraries", required=True)
    args = parser.parse_args()
    sys.dont_write_bytecode = True
    sys.path.insert(0, args.libraries)
    profiles = load(args.libraries, "make-profile-library")
    fasteners = load(args.libraries, "make-fastener-library")
    groups = os.path.join(args.libraries, "profiles")

    connections = profiles.read_connections(groups)
    check(connections, "the group files list no connection")
    entries, _, _ = profiles.read_groups(groups, set())
    rows = {e["id"]: {r["name"] for r in e.get("rows") or [] if isinstance(r, dict)} for e in entries}
    rows.update({item["id"]: {r["name"] for r in item["rows"]} for item in fasteners.standards(fasteners.SIZES)})
    components = [{"id": e["id"], "build": e["build"]} for e in entries if e.get("build")]
    for connection in connections:
        name = connection["id"]
        check(profiles.profile_for(connection, components) is not None, f"{name} fits no profile")
        named = [connection["part"]] if connection.get("part") else []
        for part in named + [s["screw"] for s in connection.get("screws") or []]:
            check(part["component"] in rows, f"{name}: the library has no {part['component']}")
            if part.get("config"):
                check(part["config"] in rows.get(part["component"], ()),
                      f"{name}: {part['component']} has no row {part['config']}")

    for component in components:
        build = component["build"]
        threads = max((sum(1 for h in code["holes"] if h["at"] == "end")
                       for code in build.get("machining_codes") or []), default=0)
        bores = sum(1 for f in build.get("frames") or [] if f["kind"] == "bore")
        # The rail's core is open on one side: it holds no connection.
        check(threads <= bores or component["id"] == "pcsp-rail-i8",
              f"{component['id']}: {threads} threads in its cores, {bores} core bores listed")

    wrong = copy.deepcopy(connections[0])
    wrong["machining"][0]["hole"]["dept"] = "15 mm"
    check(any("dept" in fault for fault in profiles.connection_faults(wrong)), "a misspelled field is not refused")
    wrong = copy.deepcopy(connections[0])
    del wrong["source"]
    check(any("source" in fault for fault in profiles.connection_faults(wrong)), "a missing source is not refused")

    if FAILURES:
        sys.exit("library connections: " + "\n  ".join(["failed"] + FAILURES))
    print(f"library connections: {len(connections)} connections, each with its source, parts and a profile")


if __name__ == "__main__":
    main()
