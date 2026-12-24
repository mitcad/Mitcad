# A rounding's end under the foot of a boss: 6214

mitcad#6214: a rounding whose contact on one face runs under the foot of a
boss standing on that face just before the rounding's end, at a face at the
end that is square to the edge. 0502 makes such ends where the face at the end
cuts the blend along the spine
([fillet-rolling-ball.md](fillet-rolling-ball.md)); 5126 lets the rounding of
a concave edge run on over a boss's foot between its ends
([fillet-rounding-past-posts-in-its-band-5126.md](fillet-rounding-past-posts-in-its-band-5126.md)).
Back to the [port's README](../README.md).

## The case

A box of a `.f3d` design (its row is `tools/cli/f3d-designs/6de035fa.txt`):
twelve ribs 3 wide and 5 high stand square against its walls, and the twelve
short edges between the ribs' tops and the walls are rounded with 10 in one
rounding.

- On one wall N stand two slotted bosses 3 high, their ends round (radius
  10.5), their feet chamfered with 3 (cones of radius 13.5 on N), 110 apart.
- A rib beside each boss: seen from the boss's axis the rib's sides lie 3.5
  and 6.5 off. The contact on N, 10 above the rib's top, lies 12 below the
  axis of the boss's round end. The foot's circle runs 0.17 above that line at
  the farther side and 1.04 below it at the nearer one: the contact leaves N
  across the circle 2.7 before the end and does not come back.
- The two ends are each other's mirror image. The other 22 ends of the
  rounding are clear of the bosses.

The piece of the analytic blend ended where the contact left N, and the
corner at the nearer side failed ("OneCorner : bouchon non ecrit"). MitCad
built the twelve edges one by one then, those two in ways of its own (the
body filled past the feet, and the feet cleared and put back).

## 6214-chfi3d-rounding-end-at-a-square-face-under-the-foot-of-a-boss

- `ChFi3d_KPartCutToEndOverGap` (0502) had the topology: the face beyond B
  cuts the blend from where the contact left N up to the point Q where the
  blend, B and the face at the end Fe meet; Fe grows up, its edge with N
  prolonged to Q' on B's edge, a new edge from Q to Q' between B and Fe. But
  it looked for a piece whose other contact ends on no edge, as where N goes
  on past the gap. Here the blend is one piece, its other contact already on
  Fe's edge at the end, and no piece was found. It also wanted Fe's own cut
  of the blend to have a length along the spine, which it has not with Fe
  square to the spine: that cut is the blend's section.
- The piece at the end is taken too where its other contact ends on Fe's edge
  at the end's vertex and its contact on N leaves N before that section. It
  is cut back to the section where its contact leaves N.
- With Fe square to the spine (that section lies in Fe's surface) B's cut
  is the one piece added, and the section its end. Q is then the point of B's
  cut in that section nearest to the contact on N, on B itself. Only for
  roundings that B's side cuts (`ChFi3d_RisesFromFace`, 5126), and only
  where Q' lies beyond the end's vertex: Fe grows. Where Q' would lie on Fe's
  own edge (a hole's rim under the end) the end is made as before.
- `ChFi3d_CapOnSquareEndFace` (new): that section bounds Fe, which grows up
  to it.
- `PerformSetOfSurf` computes a rounding again where a contact stops at a
  concave edge while the other one goes on. It compares the two contacts'
  parameters, which on a piece cut by B are not of one line: at the
  rounding's first end it took the piece for such a contact, computed the
  rounding twice more, and each time the edges the end adds were added
  again (a body not valid). A piece that B cuts up to the vertex Q made at
  the end is not looked at there: its end is made.

## In the OCCT lab

The chain with and without the patch (before 6087, 6107 and 6113, which
change no fillet code). The case
6214-rib-top-rounding-end-under-a-boss-foot builds a rib beside a slotted
boss of the sizes above:

| Body | Without the patch | With it |
|---|---|---|
| the boss at 6.5, the foot over the rounding's last end | fails, "OneCorner : bouchon non ecrit" | valid, one face more, 64.3663 added |
| the boss at -3.5, over its first end | fails, the same | valid, one face more, 64.3663 added |
| the boss clear of the rib | valid, 64.3806 added | the same |
| two ribs, one of each, in one rounding | fails at both | valid, two faces more, 128.7326 added |
| the first two, the rib fused first | fail | valid, 64.3663 added |

The volumes added are the integrated ones to all digits shown.

The lab's shared set (479 cases): 4 differ. Intended: this patch's own case.
Not the patch's: 3638-offset-arc-join-volume (its edges' order, run to run),
the printed seconds of 5400-gear-both-side-faces-seconds (15.1 and 15.2), and
the validity flag of one run of 5541-half-torus-bosses-cavity-cut-arc-join,
an offset and a cut without a rounding, which varies from run to run with
and without patches. OCCT's blend and chamfer groups (754 cases): nothing
fixed, broken, changed or random (672 the same, 35 failing in both, 47
skipped).

## Reports and tests

- `geometry.port.6214`
  (`geometry/tests/port/p6214-rounding-end-under-the-foot-of-a-boss.cpp`):
  a rib 3 x 5 against a wall with a round boss of the same sizes, its axis 6.5
  and -3.5 from the rib's side and clear of it, and a rib with each in one
  rounding, fused in both orders: valid, one solid, one face more per rib,
  one cylinder of radius 10 per rib, the volume added 3 x 100 (1 - pi/4) less
  what the foot already fills, integrated, within 1e-4 (64.3663 under the
  foot, 64.3806 clear of it).
- The design's row `tools/cli/f3d-designs/6de035fa.txt`
  (`f3d.slow_designs.6de035fa`): its check script reads in the import's trace
  that every rounding of edge groups apart is built in one go.
