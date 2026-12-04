# SPDX-License-Identifier: MIT
# Drafts the stress corpus left refused without their cause (mitcad#3115),
# rebuilt from their dimensions: a pad over a cylinder's rim at its seam
# (port patch 3115), a cone that narrows to a point past a pad and holes,
# a hollow whose thin wall the drafted side cuts through (refused in words)
# and one whose thick wall holds.
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_hollows_and_seams.cpp)
add_test(NAME geometry.draft_hollows_and_seams COMMAND test_geometry_loft_shell draft_hollows_and_seams)
set_tests_properties(geometry.draft_hollows_and_seams PROPERTIES TIMEOUT 300)
