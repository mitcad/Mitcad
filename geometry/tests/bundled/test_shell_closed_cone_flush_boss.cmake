# SPDX-License-Identifier: MIT
# A cone 1000 tall with a boss flush with its top rim (a concave crease of
# 0.143 degrees between their sides), shelled 0.06 mm with no face removed
# (mitcad#4663, OCCT port patch 4663, the stress item S6733 rebuilt): one
# valid solid with one void, the wall's volume and its walls where they
# should be; not "the offset faces do not close up".
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_closed_cone_flush_boss.cpp)
add_test(NAME geometry.shell_closed_cone_flush_boss COMMAND test_geometry_loft_shell shell_closed_cone_flush_boss)
set_tests_properties(geometry.shell_closed_cone_flush_boss PROPERTIES TIMEOUT 300)
