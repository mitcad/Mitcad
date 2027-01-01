# SPDX-License-Identifier: MIT
# Drafts whose sides meet in a point or a ridge at the opposite face: a
# pyramid and a roof at three sizes, other outlines, on a plate, both halves
# and a parting line, and the refusal of a steeper angle (mitcad#8035).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_to_a_point.cpp)
add_test(NAME geometry.draft_to_a_point COMMAND test_geometry_loft_shell draft_to_a_point)
set_tests_properties(geometry.draft_to_a_point PROPERTIES TIMEOUT 100)
