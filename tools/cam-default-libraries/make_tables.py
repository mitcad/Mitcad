#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Writes the default tool tables (milling-metric.csv, drills-metric.csv); then libraries.py makes
MitCad's default tool libraries (resources/cam/tools) from them.
One row per tool; dimensions in mm: D x flute x shank x OAL (AliExpress-style series, user 2026-12-13).
Stick-out rule (user 2026-12-13): 4 x D; when the flutes are longer, flute + 2 mm. Never more than OAL - 1.5 x shank grip.
check = '?' marks figures to confirm. Re-run after any change: python3 make_tables.py"""
import csv, math, os
here = os.path.dirname(os.path.abspath(__file__))

def stick(d, flute, shank, oal, fixed=None):
    if fixed is not None:
        return fixed
    s = max(4 * d, flute + 2)
    s = math.ceil(s)
    return min(s, oal - 1.5 * shank) if oal else s

rows = []
def add(lib, id_, family, name, kind, params, d, flute, shank, oal, flutes, mat, note="", check="", fixed=None):
    id_ = "mm-" + id_.replace(".", "p")  # ids: letters, digits, - and _ only (valid_id)
    rows.append(dict(library=lib, id=id_, family=family, name=name, kind=kind, params=params, D=d, flute=flute,
                     shank=shank, OAL=oal, stickout=stick(d, flute, shank, oal, fixed), flutes=flutes,
                     tool_material=mat, note=note, check=check))

M = "milling-metric"
# End mills: user's AliExpress HRC55 series (their own libraries), 20 mm added.
em = {2: (6, 4, 50), 3: (8, 4, 50), 4: (10, 4, 50), 5: (13, 5, 50), 6: (15, 6, 50), 8: (20, 8, 60),
      10: (25, 10, 75), 12: (30, 12, 75), 16: (40, 16, 100), 20: (45, 20, 100)}
for d, (f, s, o) in em.items():
    add(M, f"em3a-{d}", "Aluminium end mill 3F", f"{d} mm 3F aluminium end mill", "flat", "", d, f, s, o, 3, "carbide",
        "uncoated/DLC, high helix; aluminium, plastics", "?" if d == 20 else "")
for d, (f, s, o) in em.items():
    add(M, f"em4-{d}", "General end mill 4F", f"{d} mm 4F end mill", "flat", "", d, f, s, o, 4, "carbide",
        "AlTiN class; steel, stainless, cast iron", "?" if d == 20 else "")
for d, f in [(0.5, 1.5), (1, 3), (1.5, 4)]:
    add(M, f"em2m-{d}", "Micro end mill 2F", f"{d} mm 2F micro end mill", "flat", "", d, f, 4, 50, 2, "carbide", "", "?" if d == 0.5 else "")
for d, r in [(6, 0.5), (8, 0.5), (10, 0.5), (10, 1), (12, 1), (16, 1)]:
    f, s, o = em[d]
    add(M, f"bull-{d}-r{r}", "Bull nose 4F", f"{d} mm R{r} 4F bull nose", "bull", f"corner_radius={r}", d, f, s, o, 4, "carbide", "", "?")
for d, f, s, o in [(1, 2, 4, 50), (2, 4, 4, 50), (3, 6, 4, 50), (4, 8, 4, 50), (6, 12, 6, 50), (8, 16, 8, 60), (10, 20, 10, 75), (12, 24, 12, 75)]:
    add(M, f"ball-{d}", "Ball end mill 2F", f"{d} mm 2F ball end mill", "ball", "", d, f, s, o, 2, "carbide", "", "?")
# Hole tools that are not plain drills.
for d, s, o in [(6, 6, 50), (8, 8, 60), (10, 10, 75), (12, 12, 75)]:
    add(M, f"spot-{d}", "Spot drill 90°", f"{d} mm 90° spot drill", "spot_drill", "point_angle=90", d, d / 2, s, o, 2, "carbide", "also small chamfers", "?")
taps = [("M3", 3, 0.5, 2.5, 9, 3.5, 56), ("M4", 4, 0.7, 3.3, 12, 4.5, 63), ("M5", 5, 0.8, 4.2, 13, 6, 70),
        ("M6", 6, 1.0, 5.0, 15, 6, 80), ("M8", 8, 1.25, 6.8, 18, 8, 90), ("M10", 10, 1.5, 8.5, 20, 10, 100),
        ("M12", 12, 1.75, 10.2, 24, 9, 110)]
for n, d, p, td, f, s, o in taps:
    add(M, f"tap-sp-{n}", "Tap, spiral point (through)", f"{n}x{p} spiral point tap", "tap", f"pitch={p}; tap_drill={td}", d, f, s, o, 3, "hss", "HSS-E, through holes", "?")
for n, d, p, td, f, s, o in taps:
    add(M, f"tap-sf-{n}", "Tap, spiral flute (blind)", f"{n}x{p} spiral flute tap", "tap", f"pitch={p}; tap_drill={td}", d, f, s, o, 3, "hss", "HSS-E, blind holes", "?")
form = {"M3": 2.8, "M4": 3.7, "M5": 4.6, "M6": 5.6, "M8": 7.4}
for n, d, p, td, f, s, o in taps:
    if n in form:
        add(M, f"tap-fm-{n}", "Tap, forming", f"{n}x{p} forming tap", "tap", f"pitch={p}; forming; tap_drill={form[n]}", d, f, s, o, 0, "hss", "no chips; bigger drill", "?")
for d, f, s, o in [(3, 12, 3, 50), (4, 15, 4, 50), (5, 15, 5, 50), (6, 20, 6, 50), (8, 25, 8, 60), (10, 30, 10, 75), (12, 30, 12, 75)]:
    add(M, f"ream-{d}", "Reamer H7", f"{d} mm H7 reamer", "reamer", "", d, f, s, o, 6, "carbide", "", "?")
for d, tip, s, o in [(6.3, 1.5, 5, 45), (10.4, 2.5, 6, 50), (16.5, 3.2, 10, 60), (20.5, 3.5, 10, 63)]:
    add(M, f"csk-{d}", "Countersink 90°", f"{d} mm 90° countersink", "countersink", f"angle=90; tip_diameter={tip}", d, (d - tip) / 2, s, o, 3, "hss", "DIN 335", "?")
for n, d, pil, s, o in [("M3", 6.5, 3.4, 5, 71), ("M4", 8, 4.5, 5, 71), ("M5", 10, 5.5, 8, 80), ("M6", 11, 6.6, 8, 80), ("M8", 15, 9, 12.5, 100), ("M10", 18, 11, 12.5, 100)]:
    add(M, f"cbore-{n}", "Counterbore (cap screw)", f"{n} counterbore {d}/{pil}", "counterbore", f"pilot_diameter={pil}; pilot_length=5", d, 10, s, o, 3, "hss", "ISO 4762 heads", "?")
for d, s, o, use in [(4, 4, 50, "M6 and up"), (6, 6, 50, "M10 and up"), (10, 10, 75, "M16 and up")]:
    add(M, f"tmill-{d}", "Thread mill single-form 60°", f"{d} mm 60° single-form thread mill", "thread_mill", "angle=60", d, 1.5, s, o, 3, "carbide", use, "?")
add(M, "bhead-50", "Boring head", "50 mm boring head", "boring_head", "min_diameter=8; max_diameter=60", 20, 30, 20, 0, 1, "insert", "set D to the bore", "?", fixed=110)
# Other.
for d, s, o in [(6, 6, 50), (10, 10, 75), (12, 12, 75)]:
    add(M, f"cham-{d}", "Chamfer mill 90°", f"{d} mm 90° chamfer mill", "chamfer", "angle=90; tip_diameter=0", d, d / 2, s, o, 3, "carbide", "deburring", "?")
add(M, "face-50", "Face mill 45°", "50 mm 45° face mill", "face_mill", "", 50, 6, 22, 0, 5, "insert", "45° lead cuts as flat for now", "?", fixed=60)
add(M, "face-63", "Face mill 45°", "63 mm 45° face mill", "face_mill", "", 63, 6, 22, 0, 6, "insert", "45° lead cuts as flat for now", "?", fixed=60)
add(M, "shoulder-16", "Shoulder mill 90° (APKT 1135)", "16 mm 90° shoulder mill", "flat", "", 16, 9, 16, 100, 2, "insert", "indexable", "?")
add(M, "shoulder-25", "Shoulder mill 90° (APKT 1135)", "25 mm 90° shoulder mill", "flat", "", 25, 9, 25, 150, 3, "insert", "indexable", "?")
for d, w, s, o in [(12.5, 3, 6, 50), (16, 4, 8, 60), (25, 6, 12, 80)]:
    add(M, f"tslot-{d}x{w}", "T-slot / keyseat", f"{d} x {w} mm T-slot cutter", "slot_mill", "", d, w, s, o, 4, "carbide", "neck = shank", "?")
for a in (60, 90):
    add(M, f"engr-{a}", "Engraver", f"{a}° engraver 0.2 tip", "engraver", f"angle={a}; tip_diameter=0.2", 6, 5, 6, 50, 1, "carbide", "", "?")
add(M, "probe-4", "Probe", "3D probe, 4 mm ball", "probe", "", 4, 30, 6, 0, 0, "", "never cuts", "?", fixed=60)

D = "drills-metric"
DIN338 = [(0.95, 1.06, 12, 34), (1.32, 1.5, 18, 40), (1.9, 2.12, 24, 49), (2.12, 2.36, 27, 53), (2.36, 2.65, 30, 57),
          (2.65, 3.0, 33, 61), (3.0, 3.35, 36, 65), (3.35, 3.75, 39, 70), (3.75, 4.25, 43, 75), (4.25, 4.75, 47, 80),
          (4.75, 5.3, 52, 86), (5.3, 6.0, 57, 93), (6.0, 6.7, 63, 101), (6.7, 7.5, 69, 109), (7.5, 8.5, 75, 117),
          (8.5, 9.5, 81, 125), (9.5, 10.6, 87, 133), (10.6, 11.8, 94, 142), (11.8, 13.2, 101, 151), (13.2, 14.0, 108, 160),
          # Up to 20 mm (user 2026-12-14), DIN 338 jobber lengths.
          (14.0, 15.0, 114, 169), (15.0, 16.0, 120, 178), (16.0, 17.0, 125, 184), (17.0, 18.0, 130, 191),
          (18.0, 19.0, 135, 198), (19.0, 20.0, 140, 205)]
def din338(d):
    for lo, hi, f, o in DIN338:
        if lo < d <= hi or (d == lo == 0.95):
            return f, o
    return None
roles = {}
# Every 0.5 mm from 1 to 20 mm (user 2026-12-14).
for i in range(2, 41):
    roles.setdefault(i / 2, []).append("jobber")
for n, td in [("M2.5", 2.05), ("M3", 2.5), ("M4", 3.3), ("M5", 4.2), ("M6", 5.0), ("M8", 6.8), ("M10", 8.5), ("M12", 10.2)]:
    roles.setdefault(td, []).append(f"tap drill {n}")
for n, td in form.items():
    roles.setdefault(td, []).append(f"forming tap drill {n}")
for n, cd in [("M3", 3.4), ("M4", 4.5), ("M5", 5.5), ("M6", 6.6), ("M8", 9.0), ("M10", 11.0), ("M12", 13.5)]:
    roles.setdefault(cd, []).append(f"clearance {n}")
for d in sorted(roles):
    fo = din338(d)
    f, o = fo if fo else (None, None)
    # From 13.5 mm a reduced 13 mm shank (user 2026-12-14).
    shank = 13.0 if d >= 13.5 else d
    note = "; ".join(roles[d] + (["reduced 13 mm shank"] if d >= 13.5 else []))
    add(D, f"hss-{d:g}", "HSS-Co jobber drill 135°", f"{d:g} mm HSS-Co drill", "drill", "point_angle=135", d, f, shank, o, 2, "cobalt",
        note, "" if fo else "??")
for d, f, s, o in [(3, 20, 3, 50), (4, 24, 4, 55), (5, 28, 5, 60), (6, 32, 6, 65), (8, 42, 8, 80), (10, 50, 10, 90)]:
    add(D, f"cdrill-{d}", "Carbide drill 140°", f"{d} mm carbide drill", "drill", "point_angle=140", d, f, s, o, 2, "carbide", "no coolant through", "?")

for lib in (M, D):
    with open(os.path.join(here, f"{lib}.csv"), "w", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=list(rows[0].keys()))
        w.writeheader()
        for r in rows:
            if r["library"] == lib:
                w.writerow(r)
    print(lib, sum(r["library"] == lib for r in rows), "tools")
