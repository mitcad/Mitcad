#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Reference points of NACA four-digit airfoils (mitcad#6183).

    python3 -I tools/airfoil-reference.py [--rust] CODE...

Computes points of both surfaces on a chord of 1 from the formulas of the
definition (NASA TM X-3284, NASA TM 4741) with 50-digit decimal arithmetic
and no trigonometry, independently of core/sketch/src/airfoil, whose tests
hold the values printed here. These are computed values, not a published
table.

Columns: the station x of the mean line, then the upper and the lower
surface's x and y, with the standard and with the sharp trailing edge (the
last thickness coefficient 0.1036 instead of 0.1015).
"""
import sys
from decimal import Decimal as D
from decimal import getcontext

getcontext().prec = 50
STATIONS = ["0", "0.0025", "0.05", "0.3", "0.4", "0.7", "0.95", "1"]


def surfaces(code, x, last):
    m, p, t = D(code[0]) / 100, D(code[1]) / 10, D(code[2:]) / 100
    half = 5 * t * (
        D("0.2969") * x.sqrt()
        - D("0.1260") * x
        - D("0.3516") * x**2
        + D("0.2843") * x**3
        - D(last) * x**4
    )
    if m == 0:
        height, slope = D(0), D(0)
    elif x < p:
        height, slope = m / p**2 * (2 * p * x - x**2), 2 * m / p**2 * (p - x)
    else:
        q = (1 - p) ** 2
        height, slope = m / q * (1 - 2 * p + 2 * p * x - x**2), 2 * m / q * (p - x)
    cos = 1 / (1 + slope**2).sqrt()
    sin = slope * cos
    return [x - half * sin, height + half * cos, x + half * sin, height - half * cos]


def main():
    args = sys.argv[1:]
    rust = "--rust" in args
    for code in [a for a in args if a != "--rust"]:
        if len(code) != 4 or not code.isdigit():
            sys.exit(f"{code}: not a four-digit code")
        for last, name in (("0.1015", "standard"), ("0.1036", "sharp")):
            print(f"// {code} {name}" if rust else f"{code} {name}")
            for station in STATIONS:
                values = [f"{v:.12f}" for v in surfaces(code, D(station), last)]
                if rust:
                    print(f"({float(station)}, [{', '.join(values)}]),")
                else:
                    print("  ".join([f"{station:>7}"] + values))


if __name__ == "__main__":
    main()
