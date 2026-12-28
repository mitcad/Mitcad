# SPDX-License-Identifier: MIT
"""Keeps what a default tool library gave before (resources/cam/tools/earlier): MitCad tells by it a
tool of a user's copy that nobody changed from one the user did, which it does not replace unasked."""
import json, os


def keep(library, tools):
    """Called with the `tools` about to be written to the file `library`: one that differs from the
    file's gets a later version, and the form it had is added to the earlier ones."""
    if not os.path.exists(library):
        return
    with open(library, encoding="utf-8") as f:
        before = {t["id"]: t for t in json.load(f)["tools"]}
    path = os.path.join(os.path.dirname(library), "earlier", os.path.basename(library))
    earlier = []
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            earlier = json.load(f)
    for t in tools:
        old = before.get(t["id"])
        if old is None:
            continue
        t["version"] = max(t["version"], old["version"])
        if old["tool"] == t["tool"]:
            continue
        t["version"] = max(t["version"], old["version"] + 1)
        if old not in earlier:
            earlier.append(old)
    # One tool a line.
    lines = ",\n".join(json.dumps(t, ensure_ascii=False) for t in earlier)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write("[\n" + lines + "\n]\n" if earlier else "[]\n")
