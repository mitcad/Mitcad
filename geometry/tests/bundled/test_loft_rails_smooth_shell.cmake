# SPDX-License-Identifier: MIT
# A solid loft through three closed spline sections along four rails
# (mitcad#5670, GitHub mitcad/Mitcad#1776): its side faces tangent along
# the rails and pieces of one surface; Shell Inside 1 mm Sharp with one end
# removed builds well within the time limit; Thicken of the surface loft
# and Offset Face build or refuse in words well within it too. The loft's
# part traces its side faces (MITCAD_TRACE_LOFT_SIDES,
# geometry/src/loft_skin.cpp: their pole counts, which the shells' times
# follow).
target_sources(test_geometry_loft_shell PRIVATE tests/test_loft_rails_smooth_shell.cpp)
foreach(part IN ITEMS four_rails_loft four_rails_shell_inside_sharp four_rails_thicken_offset)
  add_test(NAME geometry.loft_rails_smooth_shell.${part}
           COMMAND test_geometry_loft_shell loft_rails_smooth_shell ${part})
  set_tests_properties(geometry.loft_rails_smooth_shell.${part} PROPERTIES TIMEOUT 600)
endforeach()
set_tests_properties(geometry.loft_rails_smooth_shell.four_rails_loft PROPERTIES
                     ENVIRONMENT "MITCAD_TRACE_LOFT_SIDES=1")
