# 8637

[8637-bopalgo-sections-beside-an-edge-that-lies-in-a-face.patch](../../opencascade/8637-bopalgo-sections-beside-an-edge-that-lies-in-a-face.patch)

W-637, booleans (HasEdgeBetween in BOPAlgo_PaveFiller_6.cxx, for FindSectionsBesideAnEdge), after 7446 and 8362:
the two sections a face makes with two others beside their common edge stay two edges also where that edge is on the
boundary of one of the two and lies in the other, as when a plane splits a body through one of its edges. Before,
they were taken for one edge by the reach of their vertices, and a split was valid without most of the body, or did
not split it.

Test: geometry/tests/port/p8637-sections-beside-an-edge-that-lies-in-a-face.cpp (geometry.port.8637), OCCT
alone. test_reported_sector is the ring's sector of the ticket, the cone exact and in B-splines.
test_cone_nearer_and_farther has the cone as far to the arc's other side, clear of the arc and within its
tolerance, test_arc_of_a_larger_radius an arc of 100. test_straight_edge_of_a_block is the second geometry, a block
split through its long top edge by a plane and a bent sheet, test_general_fuse the other caller.
test_wires_that_cross_within_their_vertex belongs to the
[other patch of this number](8637-brepcheck-face-wires-that-cross-within-their-common-vertex.md), without which the
reported split is whole but called not valid.
The before/after proof (`tools/occt-port-proof.py 8637-bopalgo-sections-beside-an-edge-that-lies-in-a-face`) is still to run.

## The first wrong step

The ring's sector of the test: its arc of radius 20 at z = 10 has the tolerance 0.002. The cone crosses it 3 and 27 mm
from its start. Between these two vertices run the arc, the cone's section with the plane, 0.0047 mm outside the arc,
and its section with the ring's cylinder, 0.0078 mm below it. The two sections are 0.0091 mm apart, each known to
5e-6 mm or better. ForceInterfEE, in the intersection of the section edges, made one common block of the two, 9.1e-3 wide.
Then the cylinder's lower piece ended on that edge, which runs in the plane outside the body, while the plane's piece
ended on the arc. The faces below did not close, BuilderSolid left them out (BOPAlgo_AlertSolidBuilderUnusedFaces, a
warning), and the part above the plane was a valid result alone.

Patch 7446 keeps such a pair apart, and asked for the edge between them on the boundary of both other faces. The arc is
on the cylinder's boundary and lies in the plane.

## Measured

Trials (31.12.2026) on the kernel of kernel-check, K55: MakeBlocks and BRepCheck_Face::IntersectWires were led to
copies with the two changes of this number. **The patches themselves have not run in the kernel yet.** Splits by the
plane through the edge and a face that crosses the edge twice, up to 0.002 to 0.03 mm (block: 0.0001 to 0.03) off it
between; "right" is valid with the body's volume to 0.001:

| Body, second face | Splits | Without: right / valid, wrong volume / not valid | This patch | Both |
|---|---|---|---|---|
| sector, radius 20, cone exact and in B-splines | 64 | 58 / 2 / 4 | 59 / 0 / 5 | 64 / 0 / 0 |
| sector, radius 100, the same | 64 | 60 / 1 / 3 | 60 / 0 / 4 | 64 / 0 / 0 |
| block, sheet steep or 3 degrees off the plane | 144 | 133 / 4 / 7 | 133 / 4 / 7 | 134 / 4 / 6 |
| block, sheet at every 15 degrees | 176 | 170 / 5 / 1 | 170 / 5 / 1 | 170 / 5 / 1 |

No split got worse. Among those that count as right without the patch are some that were not: the two sections taken
for one, a sliver or a whole cut was missing, with the volume of the body. With the cone as far inside the arc (-0.0047) the
sector had two solids and has three with it. In eight places the block came back as one solid, not split, and is three
with it. The test counts the solids.

Older port tests (31.12.2026, jobs 8645, 8679 and 8684): some 130 that use booleans ran with the copies led in, which count where
one of the two changes decides. In none does either, among them 2979, 3037, 3382, 3638, 3755, 5583, 6103, 6396, 6899,
7116, 7168, 7169, 7212, 7243, 7273, 7350, 7353, 7446, 7448, 7515, 7528, 7656, 8073, 8280 and 8392. The copy of
MakeBlocks had 8362 too. Not run so: 7122, 7213, 7344 and 7733, which take longer than there is time, 8362's own test,
some 250 others, OCCT's own groups and the shared cases.

The block's splits that stay wrong (W-683) are the same with and without the patch.
