# SPDX-License-Identifier: MIT
# A cut of a body the checker rejects in places of its own, away from the
# cut (mitcad#4512: a stored body's slivers): taken with those faults, not
# marked valid; the same fault on the face the cut changes still refuses it.
target_sources(test_geometry_booleans PRIVATE tests/test_cut_keeps_faults_of_its_target.cpp)
add_test(NAME geometry.cut_keeps_faults_of_its_target COMMAND test_geometry_booleans cut_keeps_faults_of_its_target)
