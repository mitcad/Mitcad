<!-- SPDX-License-Identifier: MIT -->
# The defeaturing where the gap closes beyond the adjacent faces (2715)

mitcad#2715, split from mitcad#2599. Back to the
[port's README](../README.md).

## Overview

MitCad's Delete Face (`delete_faces`, geometry/src/faceops.cpp) is OCCT's
defeaturing (`BRepAlgoAPI_Defeaturing`, `BOPAlgo_RemoveFeatures`). It fills
the gap a removed face leaves by extending the faces next to it
(`BRepLib::ExtendFace`), trimming the extensions by each other and by the
bounds of the faces they come from, and keeping the pieces that do not
reach the extensions' own bounds; then it rebuilds the solids from the
other faces and those pieces (`BOPAlgo_MakerVolume`) and merges faces of
one surface (`ShapeUpgrade_UnifySameDomain`).

A reported assembly's document deletes two faces, two pieces of one
sloped side face: each is the underside of an overhang at one end of a
rail (196 faces, 53460.981 mm3). In the file's result the overhangs go
(125.3 mm3, 194 faces): the walls below them rise until they meet the
rail's upper slope and its top, the rounded reliefs beside them rise to
the top, and the rail's end walls, slopes and top lose their parts above
the gaps. OCCT did not remove either face, also on the file's own stored
state before the delete (`BOPAlgo_AlertUnableToRemoveTheFeature`; the
import fell back to the file's bodies). Three things stood in the way:

- **The faces beyond.** The slope and the top a wall has to meet are not
  next to the removed face, so they took no part in the trimming. The
  wall's extension above the overhang reached its own bounds and was
  dropped; the rebuilding found no solid but a 168 mm3 piece, and a face
  that had to stay vanished.
- **The seam of a whole-round extension.** A rounding beside the wall
  (a cylinder of radius 2.2 whose face runs from -45 to 45 degrees about
  its frame's x axis) grows all the way round. `ExtendFace` builds such a
  face on the surface's own bounds, so its seam lay at 0 degrees, through
  the face's own region: the trimmed rounding came in two faces meeting
  at the seam, which cannot share that edge (an unclosed wire, an
  invalid solid).
- **The input's copied edges.** The rebuilding copies an edge or vertex
  whose tolerance a rounding error raises (here by 5e-15 mm), wherever it
  is. The final merge keeps the input's edges so that faces the input
  keeps apart stay apart, but not such copies: ten holes along the rail,
  each wall two pieces of one cylinder meeting across its seam, were each
  merged into one invalid face.

## 2715-bopalgo-removefeatures-gap-closed-by-the-faces-beyond-the-adjacent-ones

- `BOPAlgo_RemoveFeatures::RemoveFeatures`: a feature that fails is tried
  once more, before its warning is given, with a `FillGap` that trims the
  extended adjacent faces also by the faces adjacent to them (the faces
  beyond: `FindAdjacentFaces` collects them, `TrimExtendedFaces` adds
  copies of them to the intersection as one compound, so that they are
  not intersected with each other and the intersection's history does
  not record the input's faces as modified). The first try is OCCT's
  own; `RemoveFeature` returns whether it removed the feature and gives
  its warning only when asked (`theReportFailure`).
- `BRepLib::ExtendFace`: when a face of a periodic analytic surface grows
  all the way round and the face runs across the surface's parameter
  origin, the closed face is built on a copy of the surface turned about
  its axis (the turn whose sense brings the new origin onto the point
  opposite the middle of the face), so the seam lies opposite the face.
  The face's points stay where they are; other faces are built as before.
- `BOPAlgo_RemoveFeatures::SimplifyResult`: the merge as before (the
  input's edges and vertices still in the result kept); then, where a face
  it merged from several is invalid, the merge is done again keeping also
  the copies of input edges inside that face (`UnsplitCopy`: the only image
  of an input edge, the same curve over the same range). Valid merges
  across copied edges stay (OCCT's own defeaturing tests, the grid
  boolean/removefeatures, expect pieces of one sphere far from the removed
  face merged).

## Reports and tests

- 2715: mitcad#2715 and
  `geometry/tests/port/p2715-overhang-removed-walls-rise-to-the-faces-beyond.cpp`
  (ctest `geometry.port.2715`): a block 40 x 20 x 20 with a slot cut from
  below at one end, its inner end a half cylinder whose face runs across
  the cylinder's parameter origin, the slot's ceiling deleted: valid,
  14000 - 250 pi mm3, 10 faces (without the patch the feature is not
  removed); and a face on a cylinder from -90 to 90 degrees extended all
  the way round: its seam at 180 degrees (without the patch at 0, through
  the face). The reported delete: `geometry.delete_faces_gap_case` on the
  case `delete-two-face-gap` of `MITCAD_GEOMETRY_CASES` (the file's own
  state before the delete): the file's state after it, valid, 194 faces.
  In the OCCT lab, the cases 2715-delete-two-face-gap (the reported
  delete; without the patch not built, with it valid, 53335.658244 mm3 as
  the file's, 194 faces) and 2715-overhang-slot (the same slot made in
  DRAW). The lab's shared set (71 cases) differs only in these two;
  OCCT's groups blend, chamfer, offset and boolean (with its grid
  removefeatures) give nothing fixed, broken or changed.
