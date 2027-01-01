# 8577

[8577-chfi3d-blend-without-width-given-up-at-once.patch](../../opencascade/8577-chfi3d-blend-without-width-given-up-at-once.patch)

W-577 (ChFi3d_Builder::StoreData; ChFi3d_DerivativeBound and ChFi3d_HasNoNormal, new, in
ChFi3d_Builder_6.cxx), after 0200 and 2228: a piece of a blend without any width is given up at the first
place where it is asked for its normal. Before, up to 5.6 million places were asked first. No result changes.

Test: geometry/tests/port/p8577-blend-without-width-given-up-at-once.cpp (geometry.port.8577).
The before/after proof (`tools/occt-port-proof.py 8577`) is still to run.

## The cause

Where one of the two normals vanishes at the middle of a blend, StoreData asks at 1/3, 1/4, 1/5, ... of its
length, until the step is below the tolerance reached in 2D. A walk past a chain's end can go on where the
two faces' surfaces run into one another. Both contacts are one point there, at the same parameters on
both, so that the blend has no width and no normal anywhere, and every place was asked.

Now the part from the start up to the place just asked is measured after 1, 3, 7, ... places: the bounds of
the blend's two derivatives over it, from its poles, weights and knots. Their product is never below the
length of the normal at any place still to come. Where it is within the limit for a normal, none of those
places would be taken.

## Measured

cli.fillet_sharp_spot_chain_reported.simplified in K92, by the times between the lines of the kernel's trace
(MITCAD_TRACE_FILLET_WALK), places by the piece's length and its 2D tolerance:

| Radius | Piece | Length, 2D tolerance | Places | Time | Per place |
|---|---|---|---|---|---|
| 1 mm | after the chain | 7.37, 1.32e-6 | 5.6 million | 15.6 s | 2.8 us |
| 1 mm | before the chain | 6.07, 1.33e-6 | 4.6 million | 20.7 s | 4.5 us |
| 3 mm | after the chain | 7.29, 2.62e-6 | 2.8 million | 14.2 s | 5.1 us |
| 3 mm | before the chain | 5.99, 2.61e-6 | 2.3 million | 10.7 s | 4.7 us |

61 of the test's 72 s. In the port test, on K55's kernel (kernel-check, 31.12.2026), a strip 7.4 long with a
2D tolerance of 1e-5 was given up after 739999 places. The patch's loop, copied into that test, gave it up
after 1. A strip with a width near its start only was oriented at the tenth place by both.

## Why the time rose in K56

No patch new in K56 (8314, 8367, 8369, 8384, 8494, both of 8496, 8500) changes this loop or what it calls
(the B-spline's, the contact's and the face's values), nor the walk that leads to these pieces: 8314 looks
at straight roundings only. K55's kernel has the same loop. The work was there before, and what rose is the
time for one place: it differs by 1.8 times between two of these pieces within one run. This is from
reading and from one run's times; the patches were not taken back one by one.

## Left as it was

- Where the face's own normal vanishes, and not the blend's, the places are asked as before.
- Sections with unequal weights have a wide bound. Without width they are given up after 16383 places in the
  port test's case.
