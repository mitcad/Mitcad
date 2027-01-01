# 8780

[8780-bsplclib-span-found-is-not-past-the-last.patch](../../opencascade/8780-bsplclib-span-found-is-not-past-the-last.patch)

W-780 (BSplCLib::LocateParameter), after 7741: the span found for a parameter is never past the last one of
the range asked for. Before, where a curve's last span was one last digit long, the parameter at its start gave
the end of the knots' array, and BSplCLib_CacheParams::LocateParameter read the number behind it.

Test: geometry/tests/port/p8780-span-found-is-not-past-the-last.cpp (geometry.port.8780), OCCT alone.
The before/after proof (`tools/occt-port-proof.py 8780`) is still to run.

## The case

geometry.swept_ring_ball_memory, the part join_cut_intersect_beside_a_knot (mitcad#8179), which K96 ran for the
first time: a drum and a round post joined, cut and intersected, the drum's side a periodic cubic trimmed to a
whole turn from 5 last digits past the knot pi / 2. valgrind counts 18 reads of 8 bytes, all from one place:
ShapeAnalysis_Surface::ComputeBoxes, GeomBndLib_BSplineCurve::Box, GeomAdaptor_Curve::EvalD0,
BSplCLib_Cache::BuildCache, 0 bytes after the 128 of the cut border's flat knots.

The cut border has the knots pi / 2 + 5 digits (4 times), pi, 3 pi / 2, 2 pi and 5 pi / 2 (twice each) and the
turn's end, one last digit of 7.85 further (4 times): 16. The parameter 5 pi / 2 belongs to the span that begins
at the 12th. The span found was the 16th.

## Whose fault it is

OCCT's own, in 8.0.1 as it comes. No port patch since K54 brought it: only 7741 changes BSplCLib.cxx, and it is
older and does not touch this function. The test had not reached the place before: valgrind finds nothing in its
older part, the ring and the ball. 7741's count is right too: both knots belong in the cut curve, as they lie further apart
than the cut's tolerance. Its own test boxes curves with such starts, but not under valgrind, and the points
came out right.

The number read is taken as the span's length. The curve's coefficients are multiplied by its powers and the
parameter is divided by it, so that most numbers give the right point within rounding; 0 gives none.

## Measured

Calculated by a model of the function, not run on the kernel. Index found, of flat knots:

| Knots (degree 3) | At | Before | Now |
|---|---|---|---|
| the border above, 16 | 5 pi / 2 | 16 | 12 |
| the same | its last knot | 12 | 12 |
| 0, 1, 2 and two more, a last digit apart each, 12 | 2 | 12 | 8 |
| 0, 1, 2 and one two last digits on, 12 | 2 | 8 | 8 |
| 0, 1, one a last digit on, 2, 12 | 1 | 8 | 8 |

## What stays

- A cut may still leave a span of a last digit: the two knots were asked for. The curve's points are right in
  it; its derivatives there are divided by that length and are as inexact as at its last knot before.
