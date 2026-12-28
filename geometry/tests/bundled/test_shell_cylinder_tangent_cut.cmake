# SPDX-License-Identifier: MIT
# Shell of a cylinder with a cut whose arc is tangent to the side and to the
# cut's line (mitcad#5467, GitHub mitcad/Mitcad#1750: the shell never
# ended): the body rebuilt with MitCad's Extrude and Cut, through the whole
# height, down to a step, with a blend under the wall, and with the circle's
# seam on the line where the arc meets the side. Each shelled 2 mm inside
# (the top removed, Sharp and Rounded; the flat removed with and without
# Tangent Chain) ends within 30 s with a valid wall, open at the removed
# face, or, in the settings no wall is built for yet, an error in words.
# The fifth part, `reported`, is the reporter's own body (a cup with a
# V-shaped notch through its wall, rebuilt from its design's numbers),
# shelled 2 mm inside with the top, the notch's round, the pocket's floor or
# the bottom removed, and closed, Sharp and Rounded, each within 30 s (its
# Sharp walls that keep the notch's sides took 42 to 82 s before OCCT port
# patch 5467, and were refused before 6287, mitcad#6287: each is held to its
# volume).
# One ctest per body, traced, so that a slow step shows with its time and
# the kernel's offset its steps; the reported part also writes the kernel's
# input and result into shell-cylinder-tangent-cut-reported-dump/ in the
# build folder (MITCAD_SHELL_DUMP), for the OCCT lab.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_cylinder_tangent_cut.cpp)
foreach(part IN ITEMS through step small_blend step_on_seam)
  add_test(NAME geometry.shell_cylinder_tangent_cut.${part}
    COMMAND test_geometry_loft_shell shell_cylinder_tangent_cut ${part})
  set_tests_properties(geometry.shell_cylinder_tangent_cut.${part} PROPERTIES TIMEOUT 300
    ENVIRONMENT "MITCAD_SHELL_TRACE=1")
endforeach()
set(mitcad_shell_reported_dump "${CMAKE_CURRENT_BINARY_DIR}/shell-cylinder-tangent-cut-reported-dump")
file(MAKE_DIRECTORY "${mitcad_shell_reported_dump}")
add_test(NAME geometry.shell_cylinder_tangent_cut.reported
  COMMAND test_geometry_loft_shell shell_cylinder_tangent_cut reported)
set_tests_properties(geometry.shell_cylinder_tangent_cut.reported PROPERTIES TIMEOUT 600
  ENVIRONMENT "MITCAD_SHELL_TRACE=1;MITCAD_SHELL_DUMP=${mitcad_shell_reported_dump}")
