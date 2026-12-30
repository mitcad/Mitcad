#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Checks a Bambu-family 3MF of two bodies, of which Body1 alone prints with
supports (mitcad#7492): `enable_support` stands once, on Body1's `<object>`
in Metadata/model_settings.config, where the slicers read it; on no part and
not in the project's settings. Of File > Export
(tools/ui-export-plates-test.sh) and Send to Slicer
(tools/ui-body-process-send-test.sh).

Usage: object-supports-verify.py <file.3mf>
"""
import json
import sys
import xml.etree.ElementTree as ElementTree
import zipfile


def fail(message):
    print(f"FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def main():
    if len(sys.argv) != 2:
        fail("usage: object-supports-verify.py <file.3mf>")
    with zipfile.ZipFile(sys.argv[1]) as package:
        root = ElementTree.fromstring(package.read("Metadata/model_settings.config"))
        project = json.loads(package.read("Metadata/project_settings.config"))
    if "enable_support" in project:
        fail("the project turns supports on or off for every body")
    found = []
    for parent in root.iter():
        values = [(m.get("key"), m.get("value")) for m in parent.findall("metadata")]
        for key, value in values:
            if key == "enable_support":
                found.append((parent.tag, dict(values).get("name"), value))
    if found != [("object", "Body1", "1")]:
        fail(f"supports are set on {found}, not on Body1's object alone")
    print("ok   the supports of Body1 are on its object alone")


if __name__ == "__main__":
    main()
