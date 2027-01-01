# SPDX-License-Identifier: MIT
# Chamfers and roundings of a concave edge over a pin or stud that stands free
# beside it, under what the dressup adds (W-549): built with all of it, never
# valid and short of it.
target_sources(test_geometry_chamfer PRIVATE tests/test_dressup_over_standing_material.cpp)
add_test(NAME geometry.dressup_over_standing_material
         COMMAND test_geometry_chamfer dressup_over_standing_material)
set_tests_properties(geometry.dressup_over_standing_material PROPERTIES TIMEOUT 60)
