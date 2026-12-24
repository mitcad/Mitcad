# SPDX-License-Identifier: MIT
# The acid tests' acid-9 stage 5 (mitcad#2968): a twisted tower with a bore,
# cut by a ball, its edges to the ball's patches rounded 1 mm, shelled 1 mm
# with its top removed: one valid solid, hollow where the acid test probes
# the cavity, solid where it probes the wall.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_twisted_tower.cpp)
add_test(NAME geometry.shell_twisted_tower COMMAND test_geometry_loft_shell shell_twisted_tower)
# Traced (MITCAD_SHELL_TRACE), so that the check's log gives the time of each
# step of the shell (mitcad#6054): it took 80 to 130 s before mitcad#6071.
set_tests_properties(geometry.shell_twisted_tower PROPERTIES TIMEOUT 600
  ENVIRONMENT "MITCAD_SHELL_TRACE=1")
