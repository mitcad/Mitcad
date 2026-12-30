# SPDX-License-Identifier: MIT
# A wall past a narrow face whose rounded side only touches the face's plane
# is told not to be continued under it before the material is split
# (mitcad#7909, GitHub #2099).
target_sources(test_geometry_chamfer PRIVATE tests/test_wall_only_touches_7909.cpp)
add_test(NAME geometry.wall_only_touches_7909 COMMAND test_geometry_chamfer wall_only_touches_7909)
set_tests_properties(geometry.wall_only_touches_7909 PROPERTIES TIMEOUT 60)
