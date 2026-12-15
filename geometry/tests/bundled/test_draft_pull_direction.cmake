# SPDX-License-Identifier: MIT
# Drafts with a pull direction given apart from the fixed plane: a cube's
# side pulled along and against the plane's normal, a two-sided draft whose
# pull lies in the plane refused in words, and the reported half-tube's end
# face drafted about its straight edge along the pull direction (mitcad#4619).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_pull_direction.cpp)
add_test(NAME geometry.draft_pull_direction COMMAND test_geometry_loft_shell draft_pull_direction)
set_tests_properties(geometry.draft_pull_direction PROPERTIES TIMEOUT 300)
