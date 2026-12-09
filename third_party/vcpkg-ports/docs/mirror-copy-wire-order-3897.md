<!-- SPDX-License-Identifier: MIT -->
# A mirrored copy's wires in the reverse order (3897)

mitcad#3897. Back to the [port's README](../README.md).

## Overview

- **3897** makes `BRepTools_Modifier` (under `BRepBuilderAPI_Transform`
  with a mirror, or any modification that turns faces over) give the new
  copy of each wire of a face turned over its edges in the reverse order,
  so that a mirrored copy's wires are walked as the original's are. It kept
  the order: a copy's wire was then walked from the other end of its first
  edge, and a wire through a vertex more than once could be walked another
  way and fail where the original passed.

## 3897-breptools-mirror-copy-wires-in-reverse-order

A mirror turns each face over: `BRepTools_TrsfModification::NewSurface`
sets `RevFace` for a transform with a negative determinant, and
`BRepTools_Modifier::Rebuild` gives the face's copy the reversed
orientation, so each of its wires is traversed the other way round. The
copy's wires kept the original's order of edges; a wire's first edge is
where `BRepTools_WireExplorer` and the checker's orientation walk
(`BRepCheck_Wire::Orientation`) begin, from that edge's start, which the
reversal moves to the edge's other end.

That order does not matter where each vertex of a wire is passed once. A
wire through a vertex more than once is loops touching there; at such a
vertex the explorer and the checker each take the edge that keeps the
face on its side (the sharpest turn in the face's parameters), which
closes the loop they are in, and they go on to the next loop only where it
touches the one they closed. Where the loops touch at one vertex in the
face's parameters and at another only across a periodic surface's seam (a
whole period apart), the walk must close its first loop at the first
vertex: from the second, the only edge left is the seam's other side, a
period away. The original's walk began where it got through; its mirror
image's began at the other end of the same edge and did not:
`BRepCheck_UnorientableShape` on the face, `BRepCheck_NotClosed` on its
wire, and the explorer's order not closed in the parameters. The face
itself is the same face turned over; the checker's own walk depends on the
end it begins at (the original face merely given the reversed orientation
is refused the same way, and stays so: no transform makes such a face).

The case: the boss of a reported chain link, a circle extruded from the
link's face, notched by a plane whose ellipse on the boss's cylinder meets
the boss's rim at one point, tangent to it: the boss's side face is one
wire through that point twice (its rim on one side of the notch, the notch
and the rim on the other) and up and down the seam, two loops touching at
that point and, across the seam, at the seam's top vertex. The link
mirrored in any plane was not valid, and its join with its mirror image
(the design's Combine1, item 18) kept the faulty face, so the import fell
back to the file's stored bodies.

Now `Rebuild`, for a face whose new boundary runs the other way round
(`RevFace` and `RevWires` not both or neither), puts the edges of each of
its wires' new copies in the reverse order before it adds the wires (a
wire the modification left as it was, or one already added to another
face, is kept): each sub-shape with its own orientation and location, the
wire's location, orientation and flags kept. The copy's wire is then the
original's traversed backwards from the same vertex, and is walked so. A
mirror that does not turn a face over (none does: a transform's `RevFace`
is its determinant's sign) and every other modification are unchanged.

### Reports and tests

The patch's test: [opencascade-patch-tests.md](opencascade-patch-tests.md),
section 3897.
