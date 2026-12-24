# SPDX-License-Identifier: MIT
# Move Parting Line (mitcad#5972): an 88 x 88 x 12 mm block's sides drafted
# 3 degrees about the XZ plane keep their size at their far ends and lean
# out towards the plane: Symmetric (the reporter's outline), Two Sides and
# unequal lengths (a step face in the plane), One Side about the far end
# along the pull direction; without the option as before; refused with
# fixed edges.
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_move_parting_line.cpp)
add_test(NAME geometry.draft_move_parting_line COMMAND test_geometry_loft_shell draft_move_parting_line)
set_tests_properties(geometry.draft_move_parting_line PROPERTIES TIMEOUT 300)
