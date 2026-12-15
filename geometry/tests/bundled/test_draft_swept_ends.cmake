# SPDX-License-Identifier: MIT
# The flat ends of a swept body whose top is the sweep's curved face,
# drafted about the XY plane each alone and both, leaning in and out, on a
# reported design rebuilt from its dimensions and with its top made a spline
# (mitcad#4499, port patch 4499); the two ends alone change the volume
# alike, and Two Sides and Symmetric refuse in words beside the swept top
# where an end cannot be drafted (mitcad#4642).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_swept_ends.cpp)
add_test(NAME geometry.draft_swept_ends COMMAND test_geometry_loft_shell draft_swept_ends)
set_tests_properties(geometry.draft_swept_ends PROPERTIES TIMEOUT 300)
