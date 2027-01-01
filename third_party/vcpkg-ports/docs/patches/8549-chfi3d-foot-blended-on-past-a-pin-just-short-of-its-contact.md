# 8549

[8549-chfi3d-foot-blended-on-past-a-pin-just-short-of-its-contact.patch](../../opencascade/8549-chfi3d-foot-blended-on-past-a-pin-just-short-of-its-contact.patch)

W-549 (ChFi3d_LeastWidth, new, and ChFi3d_JoinAcrossNotches in ChFi3d_Builder_2.cxx), after 7963 and 8483: a
post's foot is blended on past a pin that ends less than 0.001 mm before the blend's contact. Before, the
solid was valid and short.

Test: geometry/tests/port/p8549-foot-past-a-pin-just-short-of-the-contact.cpp (geometry.port.8549), OCCT
alone. test_foot_past_a_high_pin_just_inside_the_contact: a post of radius 10 on a plate, a pin of radius 1 and
3 high that ends 0.0001 before the contact of the foot's chamfer of 1.5, which is the reported body; the
nearest necks, the post's seam over the pin, a wider post, a pin on either side, the rounding.
test_what_the_kernel_does_not_tell_from_touching: necks under 0.0000001, never valid and short, and a rib
that much lower than the blend. The before/after proof (`tools/occt-port-proof.py 8549`) is still to run.

## The cause

The two ends of the foot at the pin are joined by a piece that runs on past it, through the neck between the
pin and the contact. Where a piece has no width, as over a rib just as high as the blend (6219, 7963), it is
dropped and each end gets a corner. A width up to 10 times the walk's tolerance, 0.001, counted as none. At a
rib's square side the corner is right; beside a round pin it was two filled faces of 1.34 mm2 that are not the
chamfer's.

## Measured

Trials (31.12.2026) on the kernel of kernel-check, K55 (without 8483): ChFi3d_JoinAcrossNotches led to a copy, the
rule switched on and off. **The patch itself has not run in the kernel yet.** The post and pin above, the foot
chamfered by 1.5:

| The pin ends before the contact by | Without | With |
|---|---|---|
| 0.0011, 0.001 | exact | exact |
| 0.0002 to 0.0000002 | valid, 0.224 mm3 short, tolerance 0.11 | exact, tolerance 0.0016 |
| 0.0001, the post's seam over the pin | valid, 0.224 mm3 short | exact |
| 0.0001, a pin of radius 3 | valid, 0.505 mm3 short | exact |
| 0.0000001 | valid, 0.224 mm3 short | not valid |
| 0.00000005 to 0.00000001 | valid, 0.224 mm3 short | not built |
| 0.0001, a square bar, one edge towards the contact, chamfered and rounded | not valid | exact |
| 0.0001 under the contact on the post, a half-round bead, the seam over it | not built | exact |

"Exact" is within 0.000001 mm3 of the foot dressed first and the pin joined after it. 26 test functions of
3470, 4672, 6219, 7814, 7892, 7893, 7963, 8288 and 8289 passed with the rule and without. Ribs 1.5 high and
0.000000005 to 0.00000005 lower are valid and exact both ways.

## Left as it was

- A pin that ends less than 0.00000001 before the contact and does not touch it: valid, 0.224 mm3 short.
- A pin that touches the contact: valid, 0.0027 mm3 too large, with a tolerance of 0.0008.
- The foot rounded, not chamfered, past a pin that ends 0.00001 or less before the contact: not built.
- A flat rib 0.0001 to 0.0000001 lower than the blend: not valid (see 7963).

A pin that stands free of the post, wholly under the blend, is not the kernel's: MitCad takes it off its face
and joins it again (`geometry/src/standing_material.hpp`).
