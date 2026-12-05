<!-- SPDX-License-Identifier: MIT -->
# Segments past the room set aside in the polygonal hidden-line removal: 3296

mitcad#3296, GitHub mitcad/Mitcad#658: placing a drawing's Base View of a
reported staircase crashed MitCad.
Back to the [port's README](../README.md).

## Overview

- **3296** keeps the polygonal hidden-line removal from writing a face's
  triangle sides past the end of the array it set aside for them. A face
  whose triangles share fewer sides than the estimate assumes overwrote the
  face's node array, and the algorithm then crashed on a node pointer that
  was a small integer.

## 3296-hlr-polygonal-segments-of-a-triangulation-past-the-estimate

`HLRBRep_PolyAlgo::StoreShell` builds, for each face with a triangulation,
an `HLRAlgo_PolyInternalData` of its nodes and triangles and calls its
`UpdateLinks` to link the triangles' sides into segments (each side once,
with the triangles on either side of it). The data's constructor sets aside
`2 + (3 T + N) / 2` segments for `T` triangles and `N` nodes: what a
triangulation needs where every side is shared by two triangles or lies on
a simple boundary loop (each boundary node then ends two boundary sides).
`UpdateLinks` adds up to three segments a triangle and never checked the
room. Where a face's triangles share fewer sides (boundary loops meeting
at a node, triangles meeting only at a corner, repeated sides), the excess
segments were written past the array, into whatever the heap held after it.

The new code makes room for a triangle's three segments before it links
the triangle's sides: where fewer than three are left, the segment array
grows to twice its size (or what is needed) in place,
`NCollection_Array1::Resize` on the data's own array, so that the caller's
reference to it stays valid (`StoreShell` goes on using it after the call,
for the nodes' normals). No pointer into the array is kept from one
triangle to the next. A segment array that is not the data's own is refused
with `Standard_ProgramError`. Triangulations within the estimate are linked
exactly as before, in the same order.

### The case

A drawing of the reported staircase (channel stringers, landings, angle
brackets, a step of welded bars copied along the flight, two handrail
pipes): its Base View from the front at the scale fitting the A1 sheet,
without hidden or tangent edges. The view's 94 bodies (7237 faces, 36270
edges, all but one on lines and conics) take the quick path (their edge
work is far over the exact algorithm's limit); they are meshed (0.27 mm,
30 degrees) and loaded into `HLRBRep_PolyAlgo`. In `Update`, `StoreShell`
faulted at the store of a node's UV (`aNod1RValues.UV = aTr->UVNode(i)`)
through a node pointer of 0x83: the node array of the face being stored,
read right after its `UpdateLinks`, held small integers (node and triangle
numbers, what a segment record holds). On Linux OCCT's signal handler
turned the fault into the error `drawing view: SIGSEGV 'segmentation
violation' detected. Address d3.`, and the view was refused; on Windows the
reporter's MitCad 0.71.0 closed a few seconds after the view started.

The test and its before/after proof:
[opencascade-patch-tests.md, 3296](opencascade-patch-tests.md#3296).
