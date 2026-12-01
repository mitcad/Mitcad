# SPDX-License-Identifier: MIT
# A delete of two faces whose neighbours the kernel's defeaturing does not
# extend to close the gap, on a case of MITCAD_GEOMETRY_CASES written by the
# import's failure dump (mitcad#2599).
target_sources(test_geometry_loft_shell PRIVATE tests/test_delete_faces_gap_case.cpp)
add_test(NAME geometry.delete_faces_gap_case COMMAND test_geometry_loft_shell delete_faces_gap_case)
set_tests_properties(geometry.delete_faces_gap_case PROPERTIES TIMEOUT 300)
