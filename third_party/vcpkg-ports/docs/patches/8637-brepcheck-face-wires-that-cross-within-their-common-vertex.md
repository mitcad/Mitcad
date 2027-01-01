# 8637

[8637-brepcheck-face-wires-that-cross-within-their-common-vertex.patch](../../opencascade/8637-brepcheck-face-wires-that-cross-within-their-common-vertex.patch)

W-637, the check of shapes (Intersect in BRepCheck_Face.cxx), after 7907: two wires of a face that cross within
a vertex they share do not intersect, measured from the vertex's own point. Before, it was measured from the end of
the first edge that has the vertex, which may be off the vertex by up to its tolerance, and a right face was called
not valid.

Test: geometry/tests/port/p8637-sections-beside-an-edge-that-lies-in-a-face.cpp (geometry.port.8637), OCCT
alone. test_wires_that_cross_within_their_vertex is a square whose corner is a vertex 0.01 mm wide, with an edge that
hangs from it and crosses a side whose end is 0.005 mm beyond the corner: 0.004 and 0.0099 mm from the vertex, which
is valid, and 0.0101 and 0.05 mm, which is not (BRepCheck_IntersectingWires). test_reported_sector is the split in
which it was found.
The before/after proof (`tools/occt-port-proof.py 8637-brepcheck-face-wires-that-cross-within-their-common-vertex`) is still to run.

## Measured

The reported face is the flat end of a ring's sector, split by a plane and a cone
([the other patch of this number](8637-bopalgo-sections-beside-an-edge-that-lies-in-a-face.md) has the case and the
table of the splits). The plane's section is on the outer wire, the cone's hangs in the face. They share a vertex of
0.00336 mm. They cross 0.00304 mm from its point and 0.00384 mm from the end of the edge that was asked.

On a plane without p-curves BRep_Tool::Parameters gives the vertex's own point, so the fault does not come there; the
test's square is a B-spline surface with p-curves for that reason.

Of the first 272 splits in that table this patch alone makes 8 right that were called not valid, one of them the
block's. It was not tried alone on the rest. A
vertex's reach is not widened: the square with a crossing 0.0101 mm from a vertex of 0.01 is not valid, as before.
