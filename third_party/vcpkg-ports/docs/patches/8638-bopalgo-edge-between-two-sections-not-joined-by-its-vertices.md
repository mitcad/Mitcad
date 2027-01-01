# 8638

[8638-bopalgo-edge-between-two-sections-not-joined-by-its-vertices.patch](../../opencascade/8638-bopalgo-edge-between-two-sections-not-joined-by-its-vertices.patch)

W-638, booleans (ForceInterfEE in BOPAlgo_PaveFiller_3.cxx, PostTreatFF and MakeBlocks in BOPAlgo_PaveFiller_6.cxx;
BOPAlgo_EdgesBetweenSections and FindEdgesOfFaces new), after 7446, 8624 and 8636: an edge of two faces and the sections of
the two with a third face, all three between the same two vertices, are one edge only where their own tolerances say
so. Before, the reach of the vertices joined them, and a split was valid with a volume up to 0.011 mm3 too small, or failed.

Test: geometry/tests/port/p8638-edge-between-two-sections-of-a-sheet.cpp (geometry.port.8638), OCCT alone.
test_reported_block has the four splits of the ticket, test_block_split_right_before two of its neighbours that were
right, one with the three edges apart and one with the three as one edge. test_edge_that_is_an_arc is the second
geometry, a ring's sector of radius 100 and 40, test_general_fuse the other caller.
The before/after proof (`tools/occt-port-proof.py 8638`) is still to run.

## The first wrong step

The block of [7169](../opencascade-patch-tests.md#7169), 30 x 20 x 10, its long top edge within 0.002, split by the plane
through that edge and by a sheet swept along (0, -0.6, 1), whose section in the plane is gap x (x - c) (x - 30) / 27000 mm off
the edge. c = 5 and gap = -0.4, traced:

- The face/face step is right: the sheet has a section with the plane, up to 0.0446 mm off the edge, one with the side
  from x = 0 to 5 and one with the top from 5 to 30, up to 0.0127 mm off. Each is known to 5e-6 mm.
- In the treatment of the sections (PostTreatFF) the edge and the plane's section are split at 5. From 0 to 5 the three
  are within 0.0026 mm of each other and become one edge, which is right. It is 0.0045 wide, and so are its vertices.
- **ForceInterfEE** then compares what has the same vertices, with twice their tolerance added, and takes for one what is
  within that for more than half of its length. From 5 to 30 this joins the top's section with the edge, and the plane's
  with the edge too. Patch 7446 keeps two such sections apart, but not each of them from the edge between them; and it
  looks for that edge before anything is split, when it still goes from 0 to 30.
- The one edge is 0.047 mm wide, and what lay between the three is lost: 0.011 mm3.

The refused split, c = 12 and gap = 0.4: from 12 to 30 the block's edge is not among the edges treated, as nothing comes near
it. The sections with the plane and with the side became one edge, 0.018 mm off the side, the block's edge stayed
beside it, and the new edge got no curve in the side (BOPAlgo_AlertBuildingPCurveFailed, then BOPAlgo_AlertBuilderFailed).

## Measured

Trials (31.12.2026) on the kernel of kernel-check, K55: PostTreatFF, ForceInterfEE, IsExistingPaveBlock and
IsMeetingApartFromVertices were led to copies of the current source with this change, and to the same copies without it.
**The patch itself has not run in the kernel yet**; it applies and compiles. IsExistingPaveBlock noted there which
section an edge is taken for, which the patch does in MakeBlocks.

| c | gap | Without: volume off, widest tolerance | With |
|---|---|---|---|
| 5 | -0.4 | -1.1e-2 mm3, 0.047 mm | -4.3e-6, 0.0045, and the sliver of 2.35e-3 mm3 that the sheet cuts off is a solid |
| 27 | 0.15 | -2.0e-3, 0.021 | -9e-8, 0.0024, and the sliver of 4.4e-4 mm3 |
| 2 | 0.15 | -1.1e-3, 0.027 | -1.4e-8, 0.0022 |
| 12 | 0.4 | refused | 0, 0.0037 |

"Off" is a volume more than 1e-5 mm3 from the body's, a tolerance above 0.006, not valid, or refused:

| Body, sheet | Splits | Off without | With |
|---|---|---|---|
| block, the ticket's 30 places | 30 | 11 | 6 |
| block, the same with the sheet 3 degrees off the plane, to either side | 60 | 8 | 8 |
| block, a parabola that crosses the edge twice, steep, 3 and 60 degrees off the plane (7169 in K55's form) | 90 | 28 | 24 |
| sector of radius 100 and 40, c 2, 5, 12 and 25, gaps from 0.08 to 0.4 to both sides | 64 | 9 | 0 |

No split got worse. The limits are those of the edges' own tolerances: three edges that lie within them for more than half
of their length are one edge as before.

Older port tests with the change led in: 1280, 2979, 3037, 3382, 3638, 3755, 5583, 5635, 6103, 6396, 6899, 7116, 7169, 7212,
7243, 7254, 7273, 7350, 7353, 7446, 7448, 7515, 7528, 7654, 7656, 8073, 8116, 8280, 8319 and 8392 pass. It decides
something in two of them, 7116 (15 times) and 7169 (27). 8637's splits have their solids and volumes; three of them are called
not valid, as that kernel lacks the second patch of that number. 8624's have the values that its page gives without it.
Not judged: 7213 and 7344 had no end in the time there is, with no check failed until then; 7168 and 8362, whose patches
that kernel lacks or has in another form, were run without the change alone. Not run: 7122, OCCT's own groups and the
shared cases.

## What stays

- The ticket's places with a gap of 0.08 to either side and c = 0.5, 2 and 5: valid, 1.8e-4 to 7.6e-4 mm3 too small, with a
  tolerance of 0.011 to 0.014. It is an earlier step: the edge/face step finds the edge in the sheet, within 0.0028 mm. An edge
  that lies in the plane and in the sheet is their section, and the section, up to 0.012 mm off, is taken for it.
- The block's splits by a parabola (W-683): their first wrong step is another one, before ForceInterfEE.
