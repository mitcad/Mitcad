#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Checks that a 3MF for PrusaSlicer has infill zones (mitcad#6068,
tools/ui-simulate-optimize-infill-test.sh): its settings have at least one
modifier volume, each with an infill density of its own.

Usage: infill-zones-verify.py <file.3mf>
"""
import re
import sys
import zipfile


def fail(message):
    print(f"FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def main():
    if len(sys.argv) != 2:
        fail("usage: infill-zones-verify.py <file.3mf>")
    with zipfile.ZipFile(sys.argv[1]) as package:
        settings = package.read("Metadata/Slic3r_PE_model.config").decode("utf-8")
    volumes = re.findall(r"<volume .*?</volume>", settings, re.S)
    zones = [v for v in volumes if 'value="ParameterModifier"' in v]
    if not zones:
        fail("no modifier volume")
    densities = [re.search(r'key="fill_density" value="([0-9.]+)%"', zone) for zone in zones]
    if not all(densities):
        fail("a modifier volume without an infill density")
    print("modifier volumes with infill " + ", ".join(f"{d.group(1)} %" for d in densities))


if __name__ == "__main__":
    main()
