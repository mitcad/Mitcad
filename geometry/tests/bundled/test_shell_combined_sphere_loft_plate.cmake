# SPDX-License-Identifier: MIT
# A body combined of a cylinder, a sphere off its axis, a loft from the
# sphere to a slanted end and a thin plate under that end, shelled inside
# with the round top and the slanted bottom open (mitcad#5367): 2 mm Rounded
# builds one valid solid, 1 mm Sharp builds or is refused in words at a
# corner whose inside walls do not meet. Each part its own ctest; a failing
# shell prints its trace. narrow_parts_kept: the body without its narrow
# parts, asked for by two cavities of one shell, is worked out once
# (mitcad#6070). passed_by_sharp_wall: which narrow faces the inside of a
# Sharp wall runs past whole (mitcad#6807).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_combined_sphere_loft_plate.cpp)
foreach(part IN ITEMS rounded_2 sharp_1 narrow_parts_kept passed_by_sharp_wall)
  add_test(NAME geometry.shell_combined_sphere_loft_plate_${part}
           COMMAND test_geometry_loft_shell shell_combined_sphere_loft_plate ${part})
  set_tests_properties(geometry.shell_combined_sphere_loft_plate_${part} PROPERTIES TIMEOUT 600)
endforeach()
