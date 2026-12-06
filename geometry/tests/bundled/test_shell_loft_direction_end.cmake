# SPDX-License-Identifier: MIT
# The reported loft (mitcad#3457, GitHub #1167): a circle 50 across 40 mm
# above a rounded rectangle 80 x 60, Tangent Edges Merge, a Direction end at
# the rectangle, shelled 2 mm Inside, Sharp, with the rectangle's end alone
# removed and with both ends removed: valid single solids by the kernel's
# own offset, the walls at 0 or 2 mm from the loft, the removed ends open,
# the side's names kept.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_loft_direction_end.cpp)
add_test(NAME geometry.shell_loft_direction_end COMMAND test_geometry_loft_shell shell_loft_direction_end)
set_tests_properties(geometry.shell_loft_direction_end PROPERTIES TIMEOUT 300)
