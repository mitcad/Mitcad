# 9114

[9114-intpatch-line-across-a-seam-the-surfaces-keep-is-not-missing.patch](../../opencascade/9114-intpatch-line-across-a-seam-the-surfaces-keep-is-not-missing.patch)

W-1114 and W-1285, sections of two parametric surfaces (EndLinesAtCrossings in IntPatch_Intersection.cxx), after 8285 and
8631: a line that goes across a seam to a crossing close beside it is not taken for missing where the surfaces do not part on
that seam. Before, Common of two bent tubes was empty and valid with the seam from about 0.0018 to 0.0038 mm beside the point:
at 0.0018 and 0.0022 always with the second tube as the object, elsewhere at some places.

Whether the vertex on a border is asked for is decided for each ray (IsOnSeamKept). It is asked for as before everywhere where
a border that is no seam is within three zones of the crossing too (IsBesideBorder).

Test: geometry/tests/port/p9114-lines-beside-a-seam-within-the-tolerance.cpp (geometry.port.9114), OCCT alone.
test_places_where_common_was_empty: Common, Fuse and Cut in both orders with the seam at eight places at which Common was
empty, 0.0018, 0.0022 and 0.0026 mm among them. test_seam_from_place_to_place: Common in both orders with the seam from 0.0017
to 0.0038 mm aside.
test_border_behind_the_seam: a border between two faces behind the seam, where the vertex has to be asked for.
The nearest cases on the other side are in older tests too: a seam on which the surfaces part (0.0039 mm aside) in
geometry.port.8285, and a border at which the vertex is asked for in geometry.port.8631.
The before/after proof (`tools/occt-port-proof.py 9114`) is still to run.

## Measured

On Linux, 1 January 2027, the tubes of geometry.port.8285 (radius 1, bent to 38 mm, 45 degrees).

A kernel with 8631 and without this patch, eight places next to each distance, how many Commons were empty and valid:

| Seam aside, mm | first tube as the object | second tube as the object |
|---|---|---|
| 0.0012, 0.0016 | 0 | 0 |
| 0.0018, 0.0022 | 2 | 8 |
| 0.0026 | 2 | 3 |
| 0.0039, 0.004 | 0 | 0 |

The seam 0.0029 to 0.0039 mm aside, which is only a part of the range, 1,998 operations Common:

| Kernel | Wrong |
|---|---|
| with 8631 | 321, each empty and valid |
| without 8631 | 4 |

- A library without 8631 to which 8631 alone was added gave the same 321.
- With the patch, built with the release's flags: 4 wrong of 3,000 from 0.0029 to 0.0044 mm, the 4 that are wrong without
  8631, and 0 of 1,400 from 0.0008 to 0.0029 mm.
- 1,024 Commons of the shapes of geometry.port.8631: 38 wrong, and none that is right without the patch.
- First tube closed with its seam 0.0003 to 0.0017 mm aside, second in halves with its border 0.0009 to 0.0017 mm aside, 576
  Commons: 67 wrong without the patch and the same 67 with it. Without IsBesideBorder 80, 13 of them right without the patch.
- geometry.port.8285, 8631 and 9114 pass, rounding to nearest, down and to zero.
- To ask for the vertex only where the crossing is on a border that is no seam (LinesCrossing::IsOnBorder) is not enough:
  geometry.port.8631 fails with that.

The fault was first seen on Windows, in geometry.port.8285 with the seam 0.0038 mm aside. The same tubes
fail on Linux at other places, so it is the rounding that differs there. No run on Windows with the patch is known yet: there
geometry.port.8285 and geometry.port.9114 have to pass.

## What stays

- The 4 places that are wrong without 8631 too, the first tube as the object, the seam 0.0038593548 to 0.0038623559 mm
  aside. GapOnSeam gives 8.1079e-06 mm for the crossing found from one line and 8.0718e-06 mm for the one found from the
  other; the limit is 8.1e-06 mm, so IsSeamApart is true for one and false for the other. W-1296 has this, and the test
  leaves these places out.
- The 67 of 576 above: there the patch leaves all as it was (W-1361). A border that is a trimming curve and no end of the
  surface's range is not seen by IsBesideBorder.
