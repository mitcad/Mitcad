# A concave edge's rounding past posts standing in its band: 5126

mitcad#5126: the rounding of a concave edge whose contact on one face N
passes over the feet of posts standing on N. 0055 cuts a convex edge's
rounding over a hole of N by the hole's wall
([fillet-edge-overflow.md](fillet-edge-overflow.md), 0055 to 0073); a
face rising from N (a post or a boss, their edge concave) was left to
OCCT's handling since mitcad#1900. Back to the [port's README](../README.md).

## The case

A lid of a `.f3d` design (a backup corpus design, Fillet8 of the lid), open
downwards: its top's underside N at z = 17.6 and its long side's inner face
at x = -13 meet in a concave edge, part of a tangent chain round the lid,
rounded with 1 together with the four edges of an opening. The rounding
fills the corner; its axis lies at x = -12, z = 16.6.

- An earlier combine leaves two posts of radius 1 hanging from N, their
  axes 1.5 from the side (x = -11.5, y = 2.44 and -2.96): they come 0.5
  from the side, into the rounding's band on N (1 wide).
- The edge between N and a post's wall is concave: the post rises from N.
- The stored body after the rounding: the rounding runs on straight past
  the posts, one cylinder face of 79.25 mm² cut by the posts' walls, and
  the walls are cut back by it (the corner's fill and the post are one
  material). 164 faces, 8770.9317 mm³.

OCCT's analytic pieces of the side's edge stopped where the contact on N
reached a post's foot (`SplitKPart`), and 0055's gap filling refused the
gaps (`ChFi3d_RisesFromFace`): the gaps were walked rolling on the foot's
circle, two spline patches of 1.06 mm² at each post. On the file's own
state before the rounding: valid, but 170 faces against 164, 0.1414 mm³ of
symmetric difference with the stored body, N kept where a post comes
nearest to the side, 0.134 mm off the file's rounding (1 − cos 30° of the
radius). The import's replay before the rounding (0.0442 mm from the file's
state at the patches' points, otherwise within its tolerance) gave the
same.

## 5126-chfi3d-concave-rounding-runs-on-past-posts-standing-in-its-band-cut-by-them

- `ChFi3d_RisesFromFace` (0055, mitcad#1900) takes the piece of the
  analytic blend before the gap: a face beyond that rises from N refuses
  0055's cut only when the piece's spine edge is convex between its two
  faces (`ChFi3d::DefineConnectType`). Such a rounding takes material away
  under N and the face beyond would have to grow down to it (OCCT's
  blend/simple S1 T1 T4 T7 U4, the reason of mitcad#1900).
- The rounding of a concave edge fills the corner on the side where the
  face beyond stands, so that face is cut back by it as a hole's wall is by
  a convex edge's rounding: `ChFi3d_FillKPartGaps` and
  `ChFi3d_FillKPartGapsAcrossEdges` fill the gap as for a hole (0055, 0071),
  and 0073 makes the pieces one face.
- Chamfers are cut by a rising face as before.

In the OCCT lab (case `5126-lid-top-rounding-past-a-cut`):

- the file's state before the rounding, the same nine edges found by their
  place: valid, 164 faces as the stored body, 8770.9319 mm³ against its
  8770.9317, the symmetric difference 0.0000 mm³, one cylinder face of
  79.25 mm² along the side, the points between the side and each post's
  foot inside the material as in the stored body;
- the side's tangent chain alone: valid, one cylinder face along the side;
- the replay's body before the rounding: valid, 8770.9319 mm³, the
  symmetric difference with the stored body 0.0000 mm³, 162 faces (the
  replay's earlier Fillet7 makes one face where the file stores two at
  each of two caps);
- the synthetic corner of the port test, posts 0.5 and 0.2 from the wall:
  valid, one face more, 6.4004 and 6.2358 mm³ added against the
  integrated 6.400378 and 6.235766 (without the patch five faces more,
  6.2590 and 6.0089 mm³); posts 1.5 from the wall, out of the band: one
  face more, the whole corner filled, as without the patch. Posts exactly
  1 from the wall touch the contact line at a point: the result is invalid
  with and without the patch (not this patch's case).

Of the lab's shared set (376 cases) 3 differ from the chain without the
patch: this case; 3638-offset-arc-join-volume (its edge order varies from
run to run); 4990-gusset-wall-foot-and-chamfer-rounding-against-the-file
(only its time, 0.0 against 0.1 s). OCCT's blend and chamfer groups against
the chain without the patch (754 cases): nothing fixed, broken, changed or
random (670 the same, 37 failing in both, 47 skipped); blend/simple S1 T1
T4 T7 U4 (mitcad#1900's) are among the same.

## Reports and tests

- `geometry.port.5126`
  (`geometry/tests/port/p5126-concave-rounding-past-posts-in-its-band.cpp`):
  a floor and a wall 30 long with two posts of radius 1 standing on the
  floor 0.5 and 0.2 from the wall and, out of the band, 1.5 from it, the
  wall's foot rounded with 1: valid, one face more, no spline face, the
  volume added 30 (1 − π/4) less what the posts already fill, integrated,
  within 1e-4. It fails without the patch (five faces more and 0.14 and
  0.23 mm³ too little, in the lab).
- The design's row `tools/cli/f3d-designs/0aed68ff.txt` (`f3d.corpus_designs`)
  without its `surface deviation:` and `face difference:` lines.
