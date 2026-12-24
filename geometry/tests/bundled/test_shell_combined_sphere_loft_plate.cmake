# SPDX-License-Identifier: MIT
# A body combined of a cylinder, a sphere off its axis, a loft from the
# sphere to a slanted end and a thin plate under that end, shelled 1 and
# 2 mm inside with the round top and the slanted bottom open (mitcad#5367):
# Rounded builds one valid solid, Sharp builds or is refused in words at a
# corner whose inside walls do not meet. Each part its own ctest; a failing
# shell prints its trace. narrow_parts_kept: the body without its narrow
# parts, asked for by two cavities of one shell, is worked out once
# (mitcad#6070).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_combined_sphere_loft_plate.cpp)
foreach(part IN ITEMS rounded_1 rounded_2 sharp_1 sharp_2 narrow_parts_kept)
  add_test(NAME geometry.shell_combined_sphere_loft_plate_${part}
           COMMAND test_geometry_loft_shell shell_combined_sphere_loft_plate ${part})
  set_tests_properties(geometry.shell_combined_sphere_loft_plate_${part} PROPERTIES TIMEOUT 600)
endforeach()
