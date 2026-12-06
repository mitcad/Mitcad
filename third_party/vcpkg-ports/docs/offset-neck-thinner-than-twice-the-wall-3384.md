<!-- SPDX-License-Identifier: MIT -->
# A neck thinner than twice the offset: no edge to intersect, the offset not done (3384)

mitcad#3384 (a stress corpus item's Shell step, which crashed; follow-up
of mitcad#3157).
Back to the [port's README](../README.md).

## Overview

- **3384** makes the offset fail cleanly, instead of crashing, where the
  image of an edge of a face gives no edge of the face's offset to
  intersect.
- The design: a 1 mm thick plate of a closed spline outline 1000 mm long,
  with a boss 0.48 across on its top whose side overhangs the outline by
  0.000001 mm, and a neck 0.4 tall lofted on its top from a 0.4 x 0.4
  square to a circle 0.4 across; then Shell 0.24 with no face removed
  (sharp joins). MitCad's first try (the geometry kernel's offset of the
  whole body) and the cavity route's offset both crashed with a
  segmentation fault; since mitcad#2968 MitCad catches such a crash, but a
  crash caught by a signal handler is no fix.

## The case

The crash was in `BRep_Tool::IsClosed`, called from
`BRepOffset_Inter2d::ConnexIntByInt` (patch 2140's test for a seam among
the edges it intersects): the edge it was given was null. The 10 x 10 piece
round the neck alone (the neck's four B-spline sides and its flat top on a
plate) crashes the same way; the boss and the spline outline play no part.
The loft has its tangent edges merged, as a new loft from the panel or MCP
takes it: the circle's two arcs on either side of its start are one edge,
and the side across it one face. Without the merge that side is two faces,
and the first offset fails another way, without the crash.

The neck is 0.4 across and the offset 0.24: thinner than twice the offset,
so the offsets of its sides turn over, past the axis. The image of the
neck's top edge on a side's offset (the section of that side's offset with
the top's, from `BRepOffset_Inter3d`) came as three pieces about 0.0005 mm
long near (-0.071, 0, 1.452), two of them the same piece running there and
back. `GetEdgesOrientedInFace` chains the image's edges that are on the
offset face, starting from an edge whose first vertex no other edge has;
these three close on themselves, and the side's surface is closed in
neither direction, so there is no edge to start from: it put a null edge in
the sequence (as it does when none of the image's edges is on the face).
`ConnexIntByInt` took the sequence's first or last edge as the edge to
intersect, and the first use of it crashed. Without patch 2140 OCCT's own
`RefEdgeInter` would have been the first use.

At 0.2 and 0.3 the same body's offset is done (no turned-over pieces at that
vertex); with the rounded join at 0.24 it is done and invalid.

## 3384-brepoffset-connected-intersection-of-an-edge-without-an-image

`GetEdgesOrientedInFace` leaves the sequence empty when none of the
image's edges is on the face, and when they close on themselves with no
edge to start from. `ConnexIntByInt` returns false where it would
intersect and either image's sequence is empty: the loop of that face's
offset cannot be closed at the vertex, and `BRepOffset_MakeOffset` ends
with `BRepOffset_CannotExtentEdge`, as where an edge cannot be extended.
Every case that reached those lines with an empty image crashed before (or,
on a face closed in a direction with none of the image's edges on it,
raised `Standard_NoSuchObject` from the vertex map), so nothing that was
done before changes.

What the offset of such a body would need is not an intersection at that
vertex at all: the neck's sides have no inside wall at this thickness.
MitCad's Shell then goes on to its cavity route (the parts of the body no
thicker than the wall left solid, mitcad#1233), whose offset fails the same
clean way here; the shell is refused in words or built by it.

## Proof

See [opencascade-patch-tests.md](opencascade-patch-tests.md#3384).
