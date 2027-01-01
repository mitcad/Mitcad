# 8661

[8661-chfi3d-circle-clear-of-a-blend-not-crossed-with-its-torus.patch](../../opencascade/8661-chfi3d-circle-clear-of-a-blend-not-crossed-with-its-torus.patch)

W-661 (ChFi3d_KPartEdgeCrossingOn; ChFi3d_SinusoidRange, ChFi3d_ArcMissesTorusPatch and
ChFi3d_KPartMissedByCircle, new, in ChFi3d_Builder_2.cxx), after 7959 and 8373: an edge that is a circle
is crossed with a blend's torus only where it comes near the blend. Before, nine tenths of the time of a
ring wall's fillet went into such crossings. No result changes.

Test: geometry.fillet_consumed_strip (the fillet within 25 times the building of its ring, the same volume
and checks as before). It took 57 to 63 times as long without the patch.
The before/after proof (`tools/occt-port-proof.py 8661`) is still to run.

## The cause

The kernel had 8373: each end of a rim is tried with the next one across the pillar only. For that one pair
ChFi3d_KPartCutChain looks for a chain of faces round the pillar, and crosses every edge of the faces it
comes to, and the edge's prolongations, with the torus. The arcs of the pillars' feet and the edges of the
floors and ceilings lie in the plane that touches the torus all round. Such a crossing is found by samples
of the whole torus and took 10 to 45 ms, a line's takes none to speak of. With two windows 18 such arcs were
crossed 84 times and took 2.3 of the fillet's 2.5 s. Nothing came of it: the points lay outside the gap, or
not between the blend's contacts.

An arc is now asked first whether it comes within 0.0001 mm of the part of the torus between the contacts
over the gap, by exact ranges, in sixteen pieces.

## Measured

Trials (31.12.2026) on the kernel of kernel-check, K55: ChFi3d_JoinAcrossNotches led to a copy of the
source, the question switched on and off. **The patch itself has not run in the kernel yet.** The ring with
five windows, 20 edges rounded with 1.5:

| | Without | With |
|---|---|---|
| the fillet | 10.85 s | 1.14 s |
| of it ChFi3d_JoinAcrossNotches | 10.11 s | 0.34 s |
| crossings that took over 2 ms | 252 | 24 |
| volume, faces | 56957.688375157, 44 | 56957.688375157, 44 |

With two windows, every arc crossed all the same, 160 of the 256 crossings asked for were refused, and none of
them had a point that counts. With one window there is no such pair and nothing changes.

65 test functions of 0241, 0581, 2365, 3470, 3816, 3996, 4672, 5283, 6219, 7758, 7814, 7892, 7893, 7959,
7963, 7976, 8288, 8289, 8294 and 8333 ran with every arc crossed that the question refuses: of 1667
crossings asked for it refused 144, and none of those had a point that counts. The checks of 7758 that fail
in that kernel failed. 40000 random arcs about random parts of a torus: none of the 8605 that go through the
part was refused.

## Left as it was

- An edge that is no circle is crossed with the whole torus as before, a line quickly.
- An arc that crosses the torus's topmost circle inside the gap, as one of a pillar's foot beside a blend's
  end does, is crossed as before.
- With this patch the test may keep its limit without 8373 as well: the pairs that 8373 leaves out are the
  same kind of crossings. This has not been measured.
