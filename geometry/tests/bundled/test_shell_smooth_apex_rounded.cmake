# SPDX-License-Identifier: MIT
# Shell, Rounded, of a body with a face ending in an apex across which it is
# smooth within a fraction of a degree (mitcad#5056, OCCT port patch 5056): a
# solid of revolution whose top leaves the axis 1e-4 and 1e-3 rad from square
# to it, shelled 2 mm inside with arc joins and the bottom removed, the
# cavity recovery refused: the kernel's wall is one valid solid, every kept
# face's inside named, the wall and the cavity where they belong.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_smooth_apex_rounded.cpp)
add_test(NAME geometry.shell_smooth_apex_rounded COMMAND test_geometry_loft_shell shell_smooth_apex_rounded)
set_tests_properties(geometry.shell_smooth_apex_rounded PROPERTIES TIMEOUT 300)
