# 8370

[8370-chfi3d-two-rims-beside-a-boss-one-of-them-just-touching-its-foot.patch](../../opencascade/8370-chfi3d-two-rims-beside-a-boss-one-of-them-just-touching-its-foot.patch)

W-370, fillets and chamfers (ChFi3d_CapAtNarrowestFoot, ChFi3d_Builder::PerformOneCorner and SplitKPart),
after 7901, 7965, W-295's patch and 8329: two rims beside a boss, blended one after the other with two sizes
of which one just meets the boss's foot or stays short of it, or with the boss's seam close beside the place
where both end, give a valid body of the exact volume. Before, most were not built or not valid.

Test: geometry/tests/port/p7758-rim-ending-beside-a-boss-it-runs-past.cpp (geometry.port.7758), OCCT alone.
test_second_rim_of_another_size_about_the_boss_s_reach: seven pairs of radii with the seam at 90, -80 and
-89 degrees and four of bevels at -80 and -89, both rims first. test_seam_close_beside_the_point_both_contacts_meet_in:
1.0 and 1.0 with the seam at -89 and -89.7, a round boss and a cone, and a tenth of the size at -80; two bevels
at a cone with the seam at -90 and -100. test_two_sizes_that_both_just_pass_the_foot_are_refused: 1.02 and 1.03,
both orders. test_rims_rounded_beside_a_cone is a case that was right already when this patch was made and that no
test showed. The before/after proof (`tools/occt-port-proof.py 8370`) is still to run.

## Measured

A trial (31.12.2026) with copies of ChFi3d_Builder_C1.cxx and ChFi3d_Builder_SpKP.cxx with this change, in
place of the kernel's functions, on the kernel of kernel-check, K55. **The patch itself has not run in the kernel
yet.** 1536 bodies: seams at 90, -90, -80, -91, -89.7 and -89.97 degrees, each rim first, a round boss and a
cone, one rim alone in six sizes and 24 pairs of sizes from 0.7 to 1.5, rounded and chamfered, and ten times
and a tenth of the size.

| | Without | With |
|---|---|---|
| valid, the volume within 0.001 mm3 | 1011 | 1485 |
| refused, not valid or wrong | 525 | 51, all refused |

None that was right before is lost. The 51:

- 48 are roundings of 1.02 and 1.03, or 1.03 and 1.02. Both end less than 0.001 under the foot without a flat
  face (7965), and their sections lie side by side, more than 0.001 and less than an edge's own width apart.
  Up to 0.001 apart (1.02 and 1.0205) they are one section, and right.
- Three are roundings of 10 at ten times the size with the seam at -89.97: the section of the boss and the
  blend breaks off beside the point where they touch, and the seam is not where it could be taken up.

The port tests of the same code (38 files, among them 7758 with the cases above, 7814, 7892 to 7894, 7901, 7907,
7925, 7963, 7968, 8286, 8288 and 8289) ran with the copies and without. Three of the new tests of 7758 failed
without (46, 27 and one check) and pass with; 13 older ones failed both times with the same lines, for patches
that the kernel of the trial lacks. Two of 7213 were left out: they are over the trial's limit of 25 s either way.
