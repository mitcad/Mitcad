# SPDX-License-Identifier: MIT
# Halves of a face on one spindle torus (built as surfaces of revolution)
# joined by a join of a body with its mirror image: one face (mitcad#4392).
target_sources(test_geometry_booleans PRIVATE tests/test_spindle_halves_join.cpp)
add_test(NAME geometry.spindle_halves_join COMMAND test_geometry_booleans spindle_halves_join)
