# SPDX-License-Identifier: MIT
"""Publish to Library to MitCad Cloud (mitcad#2907): what the stand-in and
the library folder hold.

Reads the stand-in's /fake/libraries answer (a file given as the first
argument) and checks that the library garden-parts was sent twice, as 0.1.0
with the notes typed for the reviewers and as 0.1.1 (the version raised by
itself), both in review. With the library's folder (the second argument,
the documents folder's Libraries/garden-parts) it also checks its manifest:
Garden Parts at 0.1.1 with the components bench and bench-2. Used by the
Linux and macOS wrappers of publish-library-cloud.mitcad-ui; the Windows
wrapper checks the same in PowerShell. Exit status 0 when it does; what was
found is printed.
"""
import json
import os
import sys


def main(path, folder):
    with open(path, encoding="utf-8") as answer:
        state = json.load(answer)
    libraries = [library for library in state.get("libraries", []) if library.get("key") == "garden-parts"]
    print(json.dumps(libraries))
    ok = len(libraries) == 1
    if ok:
        versions = [(v.get("version"), v.get("state")) for v in libraries[0].get("versions", [])]
        ok = versions == [("0.1.0", "in_review"), ("0.1.1", "in_review")]
        ok = ok and libraries[0]["versions"][0].get("notes") == "A garden bench."
    with open(os.path.join(folder, "mitcad-library.json"), encoding="utf-8") as manifest_file:
        manifest = json.load(manifest_file)
    components = sorted(component.get("id") for component in manifest.get("components", []))
    print(manifest.get("id"), manifest.get("name"), manifest.get("library_version"), components)
    ok = ok and manifest.get("id") == "garden-parts" and manifest.get("name") == "Garden Parts"
    ok = ok and manifest.get("library_version") == "0.1.1" and components == ["bench", "bench-2"]
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))
