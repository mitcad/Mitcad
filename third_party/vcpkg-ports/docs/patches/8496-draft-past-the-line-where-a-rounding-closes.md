# 8496, the second patch

[8496-draft-past-the-line-where-a-rounding-closes.patch](../../opencascade/8496-draft-past-the-line-where-a-rounding-closes.patch)

W-496, draft (Parameter and FreeFormGrown in Draft_Modification_1.cxx; PastClosing, MoveClosing and
ShiftParameters new; BRepTools_Modifier::Rebuild, StaysOnItsCurve and AcrossTheClosing new), after
3897, 4499 and 8494: a flat face down a post,
drafted across the rounding round the post's whole slanting rim, gives a valid body, leaning in and out.
Before, none was valid, whether the face passed the line where the rounding closes or lay beside it.

Test: geometry/tests/port/p8496-notch-in-a-rounding-beside-a-curved-wall.cpp (geometry.port.8496), OCCT
alone. test_flat_face_through_the_closing_line_drafted: the cylinder, the last weights off by 1e-14, and
the cone, by 0.05 rad in and out. test_flat_face_beside_the_closing_line_drafted: the cylinder with the
face 1 mm beside the line, which it passes leaning out. The expected body is the post cut by the leaning
plane. test_halves_cut_along_a_seam_drafted_and_joined: a block with a boss, cut in halves along the boss's
seam, the block's top drafted on each and the halves joined, by 2.5 degrees up and down; and with the
boss's foot rounded before and the rounding taken away, by 2.5 and 1. The expected volume is
calculated. The before/after proof (`tools/occt-port-proof.py 8496-draft-past-the-line-where-a-rounding-closes`) is still to run.

## Measured

A trial (31.12.2026) with copies of the draft's and the modifier's sources with this change, on the
kernel of kernel-check, K55. **The patch as it is now has not run in the kernel yet**
(K56 and K57 had its first form, see below). Volumes in mm3; all of
these are valid with the patch, and none without.

| Body, flat face at y, leaning | Without | With | Exact |
|---|---|---|---|
| cylinder, 0, in | 11293.064875 | 11293.067473 | 11293.067473 |
| cylinder, 0, out | 11971.369040 | 12739.348938 | 12739.348938 |
| cylinder, 1, in | 10338.767474 | 10338.770522 | 10338.770522 |
| cylinder, 1, out | 10975.604829 | 11782.144611 | 11782.144611 |
| cylinder, -6, in | 16946.665821 | 16946.669479 | 16946.669479 |
| cone, 0, in | 13360.725342 | 13360.739216 | 13360.739216 |
| cone, 0, out | 13046.569718 | 14817.064901 | 14817.064901 |
| cone, 1, in | 12333.533848 | 12333.548859 | 12333.548859 |

Also valid and exact with it: the cylinder at -6 and the cone at 1, leaning out. The largest tolerance is
0.00026 mm.

Three causes, one after the other:

- the vertex at the rounding's foot had a parameter on the new ellipse or hyperbola that was not its
  nearest point's: up to 6.5e-5 mm away where the curve is 1.2e-5 away. This alone made the face beside
  the line fail, leaning in;
- the edge in the closing line, once the seam of the wall and of the ring, got a made-up second curve on
  both faces. It leans now, on another curve than before, and gets the one curve that each face uses;
- leaning out, the rounding's face took the other end of its surface and was 2.4 mm2 large on the
  cylinder.

Making the surface periodic instead was tried. The bodies were valid, but the volume came out 0.85 mm3
short of 12739.35. Why was not looked for; with the closing line moved it is exact.

## An edge that stays in the seam

The patch's first form gave every edge made anew one curve on a face that keeps its surface. A body
drafted to both sides is cut in halves, drafted and joined again. Cut along the seam of a boss, each half's
wall uses one of the two curves of the edge there, and joined on their one surface they need both: with one
the roof was not valid (geometry.fillet_boss_foot_ridge failed). An edge that still runs along its old curve
keeps two now, the second as far from the first as before, where the kernel had put a line along OX.
`unused_seam_curves_with_their_edges` in geometry/src/faceops.cpp (W-372) gives the same second curve after
the draft; it finds it right now.

A second trial (31.12.2026, kernel-check's kernel, K55), without that function. Volumes in mm3 of the joined
roof; the halves were valid but for the first column's of the rounding taken away:

| Body, degrees | Modifier as before the patch | Its first form | Now | Exact |
|---|---|---|---|---|
| sharp foot, 2.5 | 127320.694462 | 127320.694462 | 127320.694462 | 127320.694463 |
| sharp foot, -2.5 | 116340.610364 | 95462.773958, not valid | 116340.610364 | 116340.610363 |
| rounding taken away, 2.5 | 128137.673899, not valid | 109661.660984, not valid | 127320.694462 | 127320.694463 |
| rounding taken away, 1 | 124321.701099, not valid | 105400.480670, not valid | 124025.498288 | 124025.498288 |

The table above came out the same with this form. The older port tests that draft or make shapes anew
passed with it: 0074, 0432, 2971, 3080, 3115, 3171, 3527, 3576, 3597, 3755, 3843, 3897, 4457, 4479, 4499,
5018, 5263, 5275, 6156, 6436, 7116, 7169, 7190, 7212, 7346, 7527, 7632, 7654, 7656, 7711, 8116, 8250 and
8287. So did 7733 and 7843, in a run of their own. 7122 and 7344 did not end within kernel-check's time, with the
trial and without it.
Those that passed with the first form are named on the
[first patch's page](8496-bopalgo-rounding-tangent-to-a-curved-wall-not-grown-over-it.md).
