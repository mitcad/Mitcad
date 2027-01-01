# SPDX-License-Identifier: MIT
# The top of a notched disc bevelled and rounded all round with the seam of
# its round wall close beside a corner of the notch (W-536). With the trace of
# the dressups' tries, so that a failure's log shows which way built it.
target_sources(test_geometry_chamfer PRIVATE tests/test_dressup_seam_beside_notch.cpp)
add_test(NAME geometry.dressup_seam_beside_notch COMMAND test_geometry_chamfer dressup_seam_beside_notch)
set_tests_properties(geometry.dressup_seam_beside_notch PROPERTIES TIMEOUT 60 ENVIRONMENT "MITCAD_DRESSUP_TRIES=1")
