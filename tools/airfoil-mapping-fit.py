#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Fits the conformal mappings of the NACA 6-series and 6A-series thickness
distributions (mitcad#6187) to published ordinates, and prints them as the
Rust tables of core/sketch/src/airfoil/conformal.rs.

    tools/airfoil-mapping-fit.py profiles.html 63 64 65 66 63A 64A 65A

`profiles.html` is the page of thickness forms, computed by the public domain
program naca456, at https://www.pdas.com/profiles.html. A family
takes some minutes: plain Python, no packages.

The mapping is that of NASA TM X-3069: a circle to a near circle, whose
logarithm of the radius is psi and whose turned angle is epsilon, and that
to the airfoil by z + 1/z. One pair of functions gives a whole family; the
thickness is a factor of both. psi is a cosine series here and epsilon the
sine series of the same coefficients, so the pair is conjugate by
construction, as a conformal mapping's has to be. The coefficients and one
factor for each thickness are fitted together, by least squares, to all the
published thicknesses of the family.

- 6-series: psi is zero at the trailing edge, which makes it sharp.
- 6A-series: fitted up to 80 % of the chord, where the straight rear begins;
  a term (1 - u) ln(1 - u), u = exp(-i phi), gives the finite angle at the
  end of the mapped shape, which is not used behind 80 %.
"""

import re
import sys
from math import acos, cos, cosh, inf, log, pi, sin, sinh, sqrt

# The number of waves and the weight of n^3 a_n that keeps the high ones
# from following the tables' rounding.
WAVES = {"63": 32, "64": 32, "65": 28, "66": 32, "63A": 28, "64A": 28, "65A": 28}
SMOOTHING = {True: 1e-5, False: 3e-5}
# The thickness whose factor is 1.
REFERENCE = 0.12


def published(path, family):
    """{thickness: [(x, half thickness, weight)]} on a chord of 1."""
    page = open(path, encoding="utf-8", errors="replace").read()
    tables = {}
    for part in re.split(r'<a id="p', page)[1:]:
        name = part[: part.find('"')]
        if not re.fullmatch(re.escape(family) + r"\d{3}", name):
            continue
        rows = re.findall(r"<tr>" + r"<td>\s*([-\d.*]+)\s*</td>" * 3 + r"</tr>", part)
        points = [(float(x) / 100, float(y) / 100) for x, y, _ in rows if "*" not in x + y]
        thickness = int(name[len(family) :]) / 100
        if family.endswith("A"):
            table = [(x, y, 1.0) for x, y in points if 0 < x <= 0.9]
            # The straight rear holds the end of the mapped shape loosely.
            at_80 = next(y for x, y in points if x == 0.8)
            end = 0.0021 * thickness
            table += [(x, at_80 + (x - 0.8) / 0.2 * (end - at_80), 0.2) for x in (0.95, 0.975)]
        else:
            table = [(x, y, 1.0) for x, y in points if 0 < x < 1]
        tables[thickness] = table
    return tables


def waves(a, phi):
    """psi, epsilon and their derivatives; a = [wedge, a0, a1, ...]."""
    c, s = cos(phi), sin(phi)
    cn, sn = 1.0, 0.0
    psi = eps = dpsi = deps = 0.0
    for n, v in enumerate(a[1:]):
        psi += v * cn
        eps += v * sn
        dpsi -= n * v * sn
        deps += n * v * cn
        cn, sn = cn * c - sn * s, sn * c + cn * s
    if a[0] and phi > 1e-12:
        radius, angle = 2 * sin(phi / 2), (pi - phi) / 2
        ln, sb, cb = log(radius), sin(angle), cos(angle)
        psi += a[0] * radius * (cb * ln - sb * angle)
        eps -= a[0] * radius * (sb * ln + cb * angle)
        dpsi += a[0] * (s * (ln + 1) - c * angle)
        deps -= a[0] * (c * (ln + 1) + s * angle)
    return psi, eps, dpsi, deps


def half_thickness(a, factor, x):
    """Half the thickness at x."""

    def point(phi):
        psi, eps, dpsi, deps = (factor * v for v in waves(a, phi))
        angle, turn = phi - eps, 1 - deps
        return (
            2 * cosh(psi) * cos(angle),
            2 * sinh(psi) * sin(angle),
            2 * sinh(psi) * cos(angle) * dpsi - 2 * cosh(psi) * sin(angle) * turn,
        )

    nose = -2 * cosh(factor * waves(a, pi)[0])
    length = 2 * cosh(factor * waves(a, 0)[0]) - nose
    phi = acos(max(-1, min(1, 2 * x - 1)))
    for _ in range(30):
        at, _, slope = point(phi)
        if abs(slope) < 1e-14:
            break
        step = max(-0.2, min(0.2, (at - nose - x * length) / slope))
        phi = min(pi, max(0, phi - step))
        if abs(step) < 1e-14:
            break
    return point(phi)[1] / length


def solve(matrix, right):
    """The solution of a linear system (Gauss, partial pivoting)."""
    n = len(right)
    m = [row[:] + [v] for row, v in zip(matrix, right)]
    for i in range(n):
        p = max(range(i, n), key=lambda r: abs(m[r][i]))
        m[i], m[p] = m[p], m[i]
        for r in range(i + 1, n):
            f = m[r][i] / m[i][i]
            for c in range(i, n + 1):
                m[r][c] -= f * m[i][c]
    x = [0.0] * n
    for i in range(n - 1, -1, -1):
        x[i] = (m[i][n] - sum(m[i][c] * x[c] for c in range(i + 1, n))) / m[i][i]
    return x


def fit(tables, count, sharp):
    """The coefficients and the largest residual (Levenberg-Marquardt)."""
    thicknesses = sorted(tables)
    others = [t for t in thicknesses if t != REFERENCE]
    free = count if sharp else count + 2

    def whole(p):
        return [0.0, -sum(p[:count])] + list(p[:count]) if sharp else list(p[:free])

    def factor(p, t):
        return 1.0 if t == REFERENCE else p[free + others.index(t)]

    def residuals(p):
        a = whole(p)
        out = [
            w * (half_thickness(a, factor(p, t), x) - y)
            for t in thicknesses
            for x, y, w in tables[t]
        ]
        return out + [SMOOTHING[sharp] * n**3 * v for n, v in enumerate(a[1:])]

    s = 0.75 * REFERENCE
    p = [-0.8 * s, -0.2 * s] if sharp else [0.02, s, -0.7 * s, -0.2 * s]
    p += [0.0] * (free - len(p)) + [t / REFERENCE for t in others]
    damping = 1e-3
    now = residuals(p)
    error = sum(v * v for v in now)
    for _ in range(60):
        columns = []
        for j in range(len(p)):
            q = p[:]
            q[j] += 1e-7
            columns.append([(u - v) / 1e-7 for u, v in zip(residuals(q), now)])
        normal = [[sum(u * v for u, v in zip(a, b)) for b in columns] for a in columns]
        right = [-sum(u * v for u, v in zip(a, now)) for a in columns]
        for _ in range(12):
            damped = [row[:] for row in normal]
            for i in range(len(p)):
                damped[i][i] *= 1 + damping
            q = [u + v for u, v in zip(p, solve(damped, right))]
            try:
                then = residuals(q)
                least = sum(v * v for v in then)
            except (OverflowError, ValueError):
                least = inf
            if least <= error:
                break
            damping *= 10
        else:
            break
        done = error - least < 1e-9 * error
        p, now, error = q, then, least
        damping = max(damping / 10, 1e-14)
        if done:
            break
    a = whole(p)
    off = [
        half_thickness(a, factor(p, t), x) - y
        for t in thicknesses
        for x, y, w in tables[t]
        if w == 1.0
    ]
    return a, max(map(abs, off)), sqrt(sum(v * v for v in off) / len(off))


def main():
    if len(sys.argv) < 3 or not set(sys.argv[2:]) <= set(WAVES):
        sys.exit(__doc__)
    for family in sys.argv[2:]:
        sharp = not family.endswith("A")
        tables = published(sys.argv[1], family)
        a, most, mean = fit(tables, WAVES[family], sharp)
        a = [round(v, 7) for v in a]
        if sharp:
            # Zero at the trailing edge with the rounded numbers too.
            a[1] = round(-sum(a[2:]), 7)
        shown = ", ".join(f"{t:g}" for t in sorted(tables))
        print(f"// {family}: thicknesses {shown}; largest difference {most:.1e}, rms {mean:.1e}")
        print(f"wedge: {a[0]!r},\nwaves: &[")
        for v in a[1:]:
            print(f"    {v:.7f},")
        print("],", flush=True)


if __name__ == "__main__":
    main()
