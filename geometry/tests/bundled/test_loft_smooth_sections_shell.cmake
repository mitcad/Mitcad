# SPDX-License-Identifier: MIT
# Lofts through two smooth closed sections, Tangent Edges Keep and Merge
# (mitcad#2271): a circle to a slot (the owner's R111 to 520 x 80) and a
# circle to a spline outline, shelled Inside, Outside and Both, Sharp and
# Rounded, walls at the thickness within 1e-6 mm (Keep through one-edge
# sections too, mitcad#2308); both as surfaces, Merge, thickened; a rounded
# rectangle to itself scaled and turned, both ends removed (mitcad#7330). One
# ctest per loft and Keep or Merge.
target_sources(test_geometry_loft_shell PRIVATE tests/test_loft_smooth_sections_shell.cpp)
foreach(part IN ITEMS circle_slot_owner_keep circle_slot_owner_merge circle_spline_keep
                      thicken_owner_merge thicken_circle_spline_merge turned_outline_open_ends)
  add_test(NAME geometry.loft_smooth_sections_shell.${part} COMMAND test_geometry_loft_shell loft_smooth_sections_shell ${part})
  set_tests_properties(geometry.loft_smooth_sections_shell.${part} PROPERTIES TIMEOUT 600)
endforeach()
