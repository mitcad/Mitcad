#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The recovery folder after a hang (tools/ui-gl-reset-lost-hang-test.sh,
mitcad#5863): one session's record, whose design file is whole and has the
parameters named.

Usage: gl-reset-lost-hang-copy.py FOLDER PARAMETER...
"""
import json
import pathlib
import sys


def main() -> int:
    folder = pathlib.Path(sys.argv[1])
    records = sorted(folder.glob("*.json"))
    if len(records) != 1:
        print(f"not one recovery record: {[r.name for r in records]}")
        return 1
    about = json.loads(records[0].read_text(encoding="utf-8"))
    data = (folder / about["project"]).read_bytes()
    if about["size"] != len(data):
        print(f"the design file has {len(data)} bytes, its record says {about['size']}")
        return 1
    names = [parameter["name"] for parameter in json.loads(data)["parameters"]]
    missing = [name for name in sys.argv[2:] if name not in names]
    if missing:
        print(f"missing in the recovery copy: {missing}; it has {names}")
        return 1
    print("ok   the recovery copy is whole and holds the last change")
    return 0


if __name__ == "__main__":
    sys.exit(main())
