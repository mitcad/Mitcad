# SPDX-License-Identifier: MIT
# A draft past a boss tangent to a spline plate's rim at its closing point,
# rebuilt from a stress-corpus design: taking the boss away left the rim in
# pieces, which the kernel's draft placed off the drafted section; they are
# joined before the draft (mitcad#3227).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_defeatured_rims.cpp)
add_test(NAME geometry.draft_defeatured_rims COMMAND test_geometry_loft_shell draft_defeatured_rims)
set_tests_properties(geometry.draft_defeatured_rims PROPERTIES TIMEOUT 300)
