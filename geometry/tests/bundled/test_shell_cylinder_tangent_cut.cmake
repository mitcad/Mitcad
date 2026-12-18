# SPDX-License-Identifier: MIT
# Shell of a cylinder with a cut whose arc is tangent to the side and to the
# cut's line (mitcad#5467, GitHub mitcad/Mitcad#1750: the shell never
# ended): the body rebuilt with MitCad's Extrude and Cut, through the whole
# height, down to a step, with a blend under the wall, and with the circle's
# seam on the line where the arc meets the side. Each shelled 2 mm inside
# (the top removed, Sharp and Rounded; the flat removed with and without
# Tangent Chain) ends within 30 s with a valid wall or an error in words.
# One ctest per body, traced, so that a slow step shows with its time.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_cylinder_tangent_cut.cpp)
foreach(part IN ITEMS through step small_blend step_on_seam)
  add_test(NAME geometry.shell_cylinder_tangent_cut.${part}
    COMMAND test_geometry_loft_shell shell_cylinder_tangent_cut ${part})
  set_tests_properties(geometry.shell_cylinder_tangent_cut.${part} PROPERTIES TIMEOUT 300
    ENVIRONMENT "MITCAD_SHELL_TRACE=1")
endforeach()
