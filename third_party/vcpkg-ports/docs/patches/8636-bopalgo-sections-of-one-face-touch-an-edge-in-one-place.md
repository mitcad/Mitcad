# 8636

[8636-bopalgo-sections-of-one-face-touch-an-edge-in-one-place.patch](../../opencascade/8636-bopalgo-sections-of-one-face-touch-an-edge-in-one-place.patch)

W-636, booleans (PerformEE in BOPAlgo_PaveFiller_3.cxx, UniteMeetings new; IsMetBySection in
BOPAlgo_PaveFiller_6.cxx; BOPAlgo_Tools::IsMeetingApartFromVertices), after 7169 and 8624: two sections of one face
that touch an edge in one place get one vertex there. Before, each meeting of two of the three had a vertex of its
own or none, and the split was not valid, with the right volume.

Test: geometry/tests/port/p8636-sections-of-one-sheet-touch-an-edge-in-one-place.cpp (geometry.port.8636), OCCT
alone: the ring's sector of 7169's last test, its arc of radius 100 or 20 touched by a sheet in B-splines, swept or a
cone. test_meetings_found_apart, test_a_meeting_left_out and test_an_arc_only_touched are the three ways in which the
one vertex was missing. test_two_crossings_stay_two is the other side of the limit: the sheet is 3.3e-5 mm past the
arc between two crossings 2 mm apart, more than the 5e-6 mm to which a section is known. test_general_fuse is the
other caller. The older neighbour is geometry.port.7169, whose straight edge does not show the fault.
The before/after proof (`tools/occt-port-proof.py 8636`) is still to run.

In K95 geometry.port.7733 failed with it: one touch was enough to hand an edge over.
[8770](8770-bopalgo-touch-hands-an-edge-over-only-between-two-sections.md) asks for sections of two pairs of faces (W-770).

## The first wrong step

The sheet meets the plane and the body's next face in two sections, each computed to 5e-6 mm. Arc and sections meet
in one point, and the post treatment of the sections finds that point three times, once for each two of them. Traced,
in mm from the arc's end (radius, sheet, place, gap: the curves are gap s^2 / 900 mm apart at s mm from the touch):

| Place | Plane's section and arc | Other section and arc | The two sections |
|---|---|---|---|
| 100, swept, 9, 0.01 | 9.0200 | 8.9999 | 8.9832 |
| 100, swept, 9, 0.017 | 9.0153 | 9.0000 | 8.9871 |
| 100, swept, 3, -0.007 | 2.9955 | 3.0000 | 2.9978 |
| 20, cone, 8, 0.030 | 8.0066 | 8.0025 | 7.9950 |
| 100, swept, 1, 0.01 | left out, 4.7e-9 mm apart | 1.0000 | left out, 4.7e-9 mm apart |
| 20, swept, 3, 0.03 | 3.0000 | left out, 2.1e-9 mm apart | 2.9950 |
| 20, cone, 6, 0.01 | the arc was not handed over | the same | 5.9998 |

## Measured

Trials (31.12.2026) on the kernel of kernel-check, K55: PerformEE and MakeBlocks were led to copies of the current
source, without and with this change. **The patch itself has not run in the kernel yet.** Not valid, of the splits of
W-621 and W-636:

| Arc, sheet | Splits | Without | With |
|---|---|---|---|
| radius 100, swept | 28 | 4 | 0 |
| radius 100, cone | 28 | 3 | 0 |
| radius 20, swept | 28 | 5 | 0 |
| radius 20, cone | 28 | 8 | 0 |
| radius 20, cone 0.0267 to 0.07 smaller, 1 to 13 mm from the end | 36 | 7 | 1 |
| radius 20, cone 0.006 to 0.05 larger, the same places | 45 | 0 | 0 |

Every split that was valid stays valid. The volumes are right to 1e-3 mm3 in all with the change; without it one in
each of the two rows of radius 20 with 28 splits was 2e-3 off.

The test of this patch in the same trial, "vertices" on the arc away from its ends, without and with:

| Split | Without | With |
|---|---|---|
| radius 100, swept, at 9, gap 0.017 | not valid, 3 vertices | valid, 1, tolerance 0.029 |
| radius 100, swept, at 3, gap -0.007 | not valid, 3 | valid, 1, 0.0022 |
| radius 20, swept, at 9, gap 0.017 | not valid, 3 | valid, 1, 0.0047 |
| radius 100, swept, at 1, gap 0.01 | not valid, 1 | valid, 1, 0.0020 |
| radius 20, swept, at 3, gap 0.03 | not valid, 2 | valid, 1, 0.0023 |
| the same in the general fuse | not valid, 2 | valid, 1, 0.0023 |
| radius 20, cone, at 6, gap 0.01 | not valid, 1 | valid, 1, 0.0029 |
| radius 20, cone, at 1, gap 0.056 | not valid, 2 | valid, 1, 0.0021 |
| two crossings, radius 100 and 20 | valid, 2 | the same, 0.0035 |

Older port tests with the change led in, all that name booleans, offsets or thick solids in their text and that
kernel-check knows, 435:

- 408 pass. The change comes into play in seven of them, in 2968, 5266, 6436, 7116, 7169 and 7333 by uniting meetings
  and in 8251 by handing an edge over.
- 7168, 7758, 7925, 8255 and 8317 fail, and fail without the change too. It does not come into play in them.
- 8367, 8384, 8483, 8494, 8496, 8506, 8519, 8548 and 8549 fail: that kernel does not have their patches. The change does
  not come into play in them either.
- 7122, 7213, 7344, 7733 and 7843 had no end within kernel-check's 40 s. 2229, 2384, 2418, 3384, 6146 and 6761 need
  MitCad's own library, 6284 does not compile there, 0353 skips itself: not run.

8624 and 8637 were not known to kernel-check yet. OCCT's own groups and the shared cases have not been run.

## Forms that did not hold

- The vertex in the middle of the meetings found, not where the edges come nearest: nearer to the crossings beside it
  in radius 100 (0.020 for 0.037 mm), but 1.23 mm wide in radius 20, 9 mm from the end, gap 0.017, by the segment
  below.
- A touch taken for a meeting by itself was not tried: a section that only comes near an edge is not split there.

## What stays

- **Wide vertices.** The patch raises no tolerance, but the builder does afterwards
  (BOPTools_AlgoTools::CorrectCurveOnSurface): it widens a vertex to where the curves of a wire cross once more beside
  it. Of the 26 splits mended seven have a vertex wider than 0.01 mm: 0.037 and 0.029 mm in radius 100, 9 mm from the
  end, with both sheets, where the crossings beside it are true ones, as far off as the meetings were found apart; and
  0.098, 0.020 and 0.13 mm in radius 20 with the cone, 4.5, 4.5 and 8 mm from the end, of which the first two were as
  wide (0.098, 0.019) and not valid before. The 0.13 mm is no crossing: Geom2dInt_GInter returns a common segment whose
  far end is not on both curves. In the plane, asked with 1e-10, they were 5.5e-7 mm apart there, and in the form
  above 2.8e-5 mm apart at an end 1.2 mm from the vertex.
  IntCurve_IntPolyPolyGen::findIntersect gives a zone of tangency that ten refinements left unresolved as a segment
  without looking at its ends (4180 mended the zone whose curves are apart all along). It is so without this patch:
  radius 20, 9 mm from the end, gap 0.03 is valid with 0.18 mm. W-688 has it.
- **One split** stays not valid: radius 20, the cone 0.055 smaller, 8 mm from the end. The meeting has its one vertex.
  Between it and the arc's start, on the side of the start, the two sections came out as one edge, 3.9e-3 mm wide,
  beside the arc, though 7446 and 8637 keep such sections apart. By what was read, not tried: they compare the
  vertices of the three, and the sections' end there and the arc's become one vertex only later. W-689 has it.
