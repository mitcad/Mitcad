#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Reference points of a wing panel's sections (mitcad#6185).

    python3 -I tools/wing-reference.py

Computes points of the sections of the panel that the Wing feature's tests
measure, independently of the feature: the airfoils' points come from
tools/airfoil-reference.py's formulas, the chord, sweep, dihedral, incidence
and twist are applied step by step as reference/solid-features.md "Wing"
defines them. These are computed values, not published ones.

Columns: the station of the airfoil's mean line, then x and y in the root's
plane of the upper and the lower surface there, millimeters.
"""
import importlib.util
import math
import pathlib
import sys
from decimal import Decimal

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("airfoil", HERE / "airfoil-reference.py")
airfoil = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(airfoil)

SPAN, ROOT, TIP = 800.0, 300.0, 180.0
SWEEP, DIHEDRAL, INCIDENCE, TWIST = 12.0, 5.0, 2.0, -3.0
PIVOT = 0.25


def section(root, tip, share):
    """Rows of a section `share` of the span from the root."""
    angle = math.radians(INCIDENCE + share * TWIST)
    chord = ROOT + share * (TIP - ROOT)
    # The quarter chord of the untwisted chord, then the point turned about.
    aft = share * SPAN * math.tan(math.radians(SWEEP))
    up = share * SPAN * math.tan(math.radians(DIHEDRAL))
    pivot = aft + (PIVOT - 0.25) * chord
    for station in ("0.05", "0.3", "0.7"):
        r = airfoil.surfaces(root, Decimal(station), "0.1015")
        t = airfoil.surfaces(tip, Decimal(station), "0.1015")
        row = []
        for k in (0, 2):
            # Both sections at their own size, blended straight.
            x = (1 - share) * ROOT * float(r[k]) + share * TIP * float(t[k])
            y = (1 - share) * ROOT * float(r[k + 1]) + share * TIP * float(t[k + 1])
            x -= PIVOT * chord
            row += [
                pivot + x * math.cos(angle) + y * math.sin(angle),
                up - x * math.sin(angle) + y * math.cos(angle),
            ]
        yield station, row


def main():
    for root, tip in (("2412", "2412"), ("2412", "0012")):
        for share in (0.0, 0.5, 1.0):
            print(f"{root} to {tip}, {share} of the span")
            for station, row in section(root, tip, share):
                print("  ".join([f"{station:>5}"] + [f"{v:.6f}" for v in row]))


if __name__ == "__main__":
    main()
