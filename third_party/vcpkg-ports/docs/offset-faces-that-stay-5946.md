<!-- SPDX-License-Identifier: MIT -->
# Faces that stay beside faces that stay, kept as they are (5946)

mitcad#5946. Back to the [port's README](../README.md).

## Overview

- **5946** makes the offset of a solid or a shell where only some faces
  move (each with an offset of its own, `SetOffsetOnFace`, the others at 0)
  from the moved faces and the faces that meet them alone. Every other face
  is kept as it is, with its surface, edges and vertices.
- The reported design: a pipe fitting of a `.f3d` file with a rounded
  thread, whose joined faces run over all the turns. A cylinder far from
  the thread is moved 0.972 mm to size it for a second thread.

## The case

Offset Face and Move Face (`move_faces`, `geometry/src/faceops.cpp`) give
the kernel the whole body, the moved faces with their offsets and every
other face at 0 (`BRepOffset_MakeOffset`, Skin, sharp joins). The kernel
offset every face, by zero where it stays, and found each edge again as the
intersection of the enlarged offsets of its two faces: first in
`BuildOffsetByInter`, then again between the built faces in
`Intersection3D` and in their parameters in `Intersection2D`.

On the reported body (31 faces) that took 2.5 s, nearly all of it the
thread's two flat ends intersected with its joined faces. The result was
not valid: the sections of an end with two thread faces that meet each
other tangentially got no common vertex, the end came out as a whole disc
and the thread's faces were dropped. None of those faces moves.

## 5946: only the moved faces and those that meet them

### 5946-brepoffset-faces-that-stay-beside-faces-that-stay-kept-as-they-are

`BRepOffset_MakeOffset::MakeOffsetShape` calls `MakeOffsetBesideMoved`
after the offsets are spread over the faces joined smoothly
(`UpdateFaceOffset`). It applies to a solid or a shell with offset 0 for
every face but those given one, sharp joins, no removed faces, no
thickening and not the complete intersection.

- **The near faces** are the moved ones and every face with an edge or a
  vertex on one of them. Each connected group of them is offset by the
  same algorithm as an open shell: its edges toward the kept faces are free
  edges there, which the offset leaves where they are.
- **The boundary edges** (`MakeBoundaryEdge`), each between one near and
  one kept face, are copied. The copy keeps the edge's curve, its curve on
  the kept face and its vertices, and gets the curve its image has on the
  new face. It takes the place of the image in the new faces and of the
  edge in the kept ones. Where a new face's edge ends at a boundary vertex
  farther off than that vertex's tolerance, a copy of the vertex with the
  tolerance needed takes its place. The given shape is not changed.
- **The result** has the shells of the given shape, each near face
  replaced by its images. A kept face is its own image (`Generated`), as a
  face at 0 had one before.
- **Where it does not apply**, the offset of the whole shape is made as
  before. That is so when every face is a near one; when an edge or a
  vertex of a face to keep lies farther off it than its tolerance (below);
  when a boundary edge has not exactly one image lying on it from end to end, within ten times
  the offset's tolerance and its own (the moved faces reach past it); when
  a shell that was closed is not, or its faces are not oriented alike; and
  when a new face is not valid (`BRepCheck_Analyzer` of the new faces).

The reported offset takes 0.15 s in the OCCT lab instead of 2.5 s and is
valid, with all 31 faces.

### A face to keep whose edge lies off it

A kept face brings its edges into the result as they are. The offset of the
whole shape makes every edge again, so it also gave a valid result for a
shape whose edges are farther off a face than their tolerance.

`cli.offset_face_loft_reported` (mitcad#2546) is such a body: a loft from a
slot to a circle, shelled 2 mm with both ends removed, its outer wall moved
2 mm out. The inner wall is one face, the offset of the loft's side. The rim
edge at the slot's end lies 0.0140 mm off that wall where the slot's lines
meet its arcs, and its tolerance is 0.0084 mm. OCCT's checker measures an
edge at 23 even points, and on the whole edge none of them is near those
places (0.00000007 mm at most). MitCad then splits the wall at its creases,
which are those places (`split_at_creases`), so the pieces end there. Four
of the ten pieces of the edge fail at their end point
(`BRepCheck_InvalidCurveOnSurface`), and OCCT's split leaves them the whole
edge's tolerance. Kept, they made the result not valid.

`IsBoundedOnSurface` therefore tests each face to be kept before anything
is offset: its edges on it and their vertices, with the checker's own
classes (`BRepCheck_Edge`, `BRepCheck_Vertex`). Where one fails, the whole
shape is offset as before the patch, from the shape as it was given. The
checker's test of a face's wires is left out: it takes seconds on a thread
face that runs over many turns, and nothing here changes a wire's course.

## Reports and tests

- Port test: `geometry/tests/port/p5946-faces-that-stay-kept-beside-moved-ones.cpp`
  (geometry.port.5946), and the lab's cases 5946-offset-beside-thread-ends
  and 5946-kept-faces; see
  [opencascade-patch-tests.md](opencascade-patch-tests.md#5946).
- The face to keep whose edge lies off it: geometry.offset_face_loft_slot_circle,
  cli.offset_face_loft_slot_circle and cli.offset_face_loft_reported.
- MitCad: the design row 63715f45 of `f3d.corpus_designs` (its second
  thread parametric and verified), recorded in
  [f3d-performance.md](../../../core/import/docs/f3d-performance.md).
