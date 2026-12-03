# A rounding that ends where its edge runs on tangentially (2972)

## 2972-chfi3d-contour-stops-at-the-selected-edges-in-a-tangent-chain

mitcad#2972, the CAD acid tests' "corner cascade" (acid-5): a block
30 x 20 x 10 from (1000, 1000, 1000), its vertical edges rounded 1.3, its
top loop 1.29, the bottom edge along x at y = 1000 bevelled 0.00002 and the
bottom edge along y at x = 1000 rounded 0.000025, both bevel and rounding
of their one edge only (Tangent Chain off). The bottom edges and the
corners' arcs are one tangent loop.

OCCT grows a contour into every edge that continues it tangentially and
cannot end a rounding at such a vertex. MitCad therefore built the rounding
over the kernel's whole chain and put the body back round the edges not
selected with booleans (runout_dressup.hpp, mitcad#2037, mitcad#2193). At
this size that failed twice over:

- the bevel's run-out ending gave a valid solid without the bevel: the join
  that puts the body back merged the 0.00002 bevel's faces away and left
  the side and the bottom meeting in one edge across a gap of 0.00002 (18
  faces, no face of the bevel). MitCad now refuses an ending that loses a
  selected edge's dressup and takes the next one (the flat end: 21 faces,
  the bevel kept);
- the rounding over the whole chain then runs into the bevel's flat ends,
  and OCCT fails there ("the geometry kernel's computation of the rounding
  ... fails"), although the selected edge is 2 mm away from the bevel.

The patch lets the kernel round exactly the selected edges:
StopChainsAtEndsOf stops a contour at an end of a given edge where the next
edge is not given, although it continues it tangentially, where that next
edge bends round the material (its centre of curvature behind the face of
the given edge it does not border: a block's rounded corner; at a slot's
rounded end the cut would groove the plate, and the contour runs on as
before), and the face that
continues one of the rounding's faces past that vertex (the corner's
rounding, tangent to the side) is the face at the end, as across a concave
crease at a turn stop (0180): in StartSol and in SplitKPart
(EndsOnTurnCrease). The corner then cuts the rounding with that face's
surface: the rounding's section is carried straight on past the vertex
until it leaves the body through the corner's rounding, in a sharp edge;
the edges beyond stay as they are. MitCad tries this first for a fillet
with Tangent Chain off and keeps its booleans for chamfers and for what the
kernel does not build.

Lab case 2972-round-ends-in-tangent-chain (the block without the top loop
and the bevel, at the origin and 1 m from it, the bottom edge at x = x0
rounded 0.5 and 0.000025 with mitcadblendends): every rounding is built, a
valid solid of 11 faces (the block's 6, the corners' 4, the rounding's 1);
at 0.5 the volume taken away is the exact region's (the corner square less
the rounding's circle carried along y over the whole block, taken from the
rounded block) within 4e-6 at the origin and 1.2e-5 at 1 m, and nothing of
the result lies inside that region. The same for a block 60 x 40 x 20 with
corners of 5, its top front edge rounded 3 and 4.8 (within 1.1e-5); a
slot's top rim edge keeps its contour of 4 edges. On MitCad's stage-4 body
of acid-5 the rounding of 0.000025 builds valid with the stop and fails
over the 7 edges of the whole contour without it. End to end (mitcad#3039,
dev 9b4299297e, with the top loop of 1.29): the rounding of 0.000025 builds
with the kernel's own ends in under a second, one face named after its
edge and the bevel kept, and the stage's checks pass. The shell of the next stage
removes only the bottom face when its Tangent Chain is off: with the
option on, the rounding joins the bottom smoothly to the side beyond, and
through the corners and the top loop to every face. Without the patch
mitcadblendends does not exist; mitcadblend (contours stopped at turns
only) rounds the whole loop. Details and the lab's regression runs:
opencascade-patch-tests.md, section 2972.
