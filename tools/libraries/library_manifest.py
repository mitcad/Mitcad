# SPDX-License-Identifier: MIT
"""The text of a library's manifest (mitcad-library.json) as the generators
write it (mitcad#6242).

MitCad reads a manifest of at most MAX_MANIFEST bytes
(core/vcs/src/library/manifest.rs). The fasteners have thousands of
configuration rows, and their `rows` blocks (standards and suppliers'
articles) written with an indented line per value would take the parts
library past that. So each row of a `rows` block is one line, the rest
indented as before; the JSON is the same. A manifest over the limit is
refused before it is written.
"""

import json
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
LIMIT_SOURCE = os.path.join(HERE, "..", "..", "core", "vcs", "src", "library", "manifest.rs")


class ManifestError(Exception):
    """A manifest that MitCad would refuse, or a limit that was not found."""


def limit(source=LIMIT_SOURCE):
    """MAX_MANIFEST in bytes, from its definition in the Rust source
    (`pub const MAX_MANIFEST: usize = 4 << 20;`)."""
    try:
        with open(source, encoding="utf-8") as f:
            text = f.read()
    except OSError as e:
        raise ManifestError(f"the manifest's size limit could not be read ({e})") from e
    match = re.search(r"pub const MAX_MANIFEST: usize = (\d+)(?: << (\d+))?;", text)
    if match is None:
        raise ManifestError(f"no MAX_MANIFEST in {source}")
    return int(match.group(1)) << int(match.group(2) or 0)


def manifest_text(manifest, ensure_ascii=True):
    """The manifest as text: indented by two, each configuration row of a
    component's `rows` on a line of its own."""
    blocks = []

    def held(component):
        rows = component.get("rows") if isinstance(component, dict) else None
        if not isinstance(rows, dict) or not rows:
            return component
        blocks.append(rows)
        return dict(component, rows=f"\0rows {len(blocks) - 1}\0")

    out = dict(manifest)
    if isinstance(out.get("components"), list):
        out["components"] = [held(component) for component in out["components"]]

    def block(match):
        rows = blocks[int(match.group(1))]
        lines = (f"        {json.dumps(name, ensure_ascii=ensure_ascii)}: "
                 f"{json.dumps(row, ensure_ascii=ensure_ascii)}" for name, row in rows.items())
        return "{\n" + ",\n".join(lines) + "\n      }"

    text = json.dumps(out, indent=2, ensure_ascii=ensure_ascii)
    return re.sub(r'"\\u0000rows (\d+)\\u0000"', block, text) + "\n"


def write_manifest(path, manifest, ensure_ascii=True):
    """Writes the manifest; ManifestError when MitCad would not read it."""
    text = manifest_text(manifest, ensure_ascii)
    size, most = len(text.encode("utf-8")), limit()
    if size > most:
        raise ManifestError(f"the manifest is {size} bytes, more than the {most} that MitCad reads")
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
