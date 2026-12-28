<!-- SPDX-License-Identifier: MIT -->
# The defeaturing's trims stopped by a cancel (3818)

mitcad#3818, a follow-up of mitcad#3813 (the Fillet panel's Cancel and Esc
stop a preview inside the kernel call). Back to the
[port's README](../README.md). The defeaturing's retry with the faces
beyond the adjacent ones is [2715](defeaturing-2715.md)'s.

## Overview

A fillet that fails at its exact size is built 0.1 % smaller, and the
strips that leaves are removed by OCCT's defeaturing
(`detail::without_strips` in geometry/src/dressup.cpp,
`BRepAlgoAPI_Defeaturing`, `BOPAlgo_RemoveFeatures`). The defeaturing grows
the faces round the strips by the strips' whole extent and trims each
grown face by the others and by its own bounds. MitCad runs it in a
progress range whose user break is the operation's cancel request
(`detail::build`), so that the Fillet panel's Cancel stops it.

The case: the wedge of [3708](fillet-plate-rounded-top-then-bottom-3708.md)
(radius 120, corners rounded with 10, 20 thick), its top outline rounded
with 10, then its bottom outline with 9.99 (0.1 % smaller than half the
thickness): a strip 0.01 high of each side face is left between the two
roundings, six strips. Their removal never ended in the OCCT lab (900 s,
up to 5.4 GB). The 9.99 rounding's corners are spindle tori (major radius
0.01, minor 9.99), grown into the whole torus, which passes through itself
at its axis.

## 3818: the trims and the retry with the faces beyond in the range

### 3818-bopalgo-removefeatures-trims-and-retry-stopped-by-a-user-break

- `FillGap::TrimExtendedFaces` trimmed each grown face by a general fuse
  run without the range (`aGFTrim.Perform()`): no user break was asked for
  10.6 s while the first face was trimmed and for 81.2 s while the sixth
  was (lab trace of the questions to the progress indicator). Each face's
  trim now has its step of the "Trimming faces" scope, and its fuse runs in
  it, so the fuse's intersection steps ask between their pairs.
- `RemoveFeatures` ran the retry with the faces beyond (2715) with no range
  at all: its gap filling and its removal. Each feature's step is now split
  between the removal and the retry, the retry's between its gap filling
  and its removal, with a user break asked after the gap filling.

Nothing changes without a user break: the same steps run, only their
ranges are given.

With the patch, a cancel 60 s into the removal was answered at 67.3 s (the
longest stretch then: one edge-face intersection against a piece of a
spindle torus, `IntTools_BeanFaceIntersector::ComputeAroundExactIntersection`
over a split face whose angle parameter spans about 20 turns, up to 14 s).
Left for mitcad#3973: that stretch, and one face-face intersection of
those faces in the rebuilding ("Performing MakeVolume operation") that
asked nothing for over 500 s; the removal itself does not end. An
extension of the spindle torus stopped at the circles where it meets its
axis was tried in the lab and did not shorten either stretch; it is not
part of the patch.

## Where the 0.82.0 preview stopped (mitcad#3818)

The kernel steps of the reported wedge's second fillet, OCCT alone in the
lab, without port patch 3708: the top rounded with 10 in 0.17 s; the
bottom with 10 failed in 0.16 s; the bottom with 9.99 (the 0.1 % smaller
retry) built in 0.002 s, valid, 20 faces; with patch 3708 the bottom with
10 builds in 0.04 s. None of these is the step that did not return. The
step after them is: where the kernel fails the bottom with 10, the 0.1 %
smaller retry (`with_shrink_retry`) builds it with 9.99 and gives the
result to `strips_to_remove` with the rounding's contact (10, the faces
meeting at right angles). That takes the faces narrower than 2e-3 of it
(0.02) that were at least twice that wide in the input: MitCad's 9.99
rounding of the wedge has the six strips 0.01 wide, beside the faces the
rounding made, named as the side faces they were (6.2 to 9.1 wide), in one
group with 12 faces beside it (at most 16 are taken): all six are removed
by `without_strips`, the removal above that does not end. A run of the
0.82.0 release's command line on the reported design with
`MITCAD_BOOLEAN_TRACE=1` would show it in that release's own code; it was
prepared, not run. Since mitcad#3973 these strips stay (they lie beside
the 9.99 rounding's corner pieces, spindle tori whose hole is narrower
than a strip), so the step returns at once.

## Reports and tests

- Port test `geometry/tests/port/p3818-defeaturing-trims-stopped-by-a-user-break.cpp`
  (ctest `geometry.port.3818`), OCCT alone: the six strips' removal with a
  progress indicator that asks for a break from inside the first trim
  (20 s in until port patch 6423, which made the removal take about 2 s)
  returns within 5 s of it, stopped (before the patch about 78 s).
- MitCad: `geometry/tests/test_fillet_wedge_cancel.cpp`
  (ctest `geometry.fillet_wedge_cancel`), its strip-removal case. Since
  mitcad#3973 `strips_to_remove` leaves strips beside a spindle torus whose
  hole is narrower than a strip (`passes_through_its_axis` in
  `geometry/src/dressup.cpp`), so these six stay and `without_strips`
  returns at once with nothing removed, within the test's 5 s reach; the
  defeaturing this patch stops is no longer reached on this wedge, and the
  patch's own test above covers it.
