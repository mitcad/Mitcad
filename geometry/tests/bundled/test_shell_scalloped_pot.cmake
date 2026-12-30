# SPDX-License-Identifier: MIT
# A pot whose side is covered by rows of hollows cut with balls, shelled
# 2 mm inside, Sharp, with its top open (mitcad#7098): the wall at its exact
# volume, also with a floor of its own thickness, 4 mm; with every edge rounded
# 1 mm (mitcad#7190), its corners the rolling ball's and setback corners, its
# roundings not measured one by one against the whole inside of the wall; and
# scaled more along its axis than across (its faces B-splines).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_scalloped_pot.cpp)
add_test(NAME geometry.shell_scalloped_pot COMMAND test_geometry_loft_shell shell_scalloped_pot)
add_test(NAME geometry.shell_scalloped_pot_every_edge_rounded
         COMMAND test_geometry_loft_shell shell_scalloped_pot_every_edge_rounded)
add_test(NAME geometry.shell_scalloped_pot_scaled COMMAND test_geometry_loft_shell shell_scalloped_pot_scaled)
set_tests_properties(geometry.shell_scalloped_pot geometry.shell_scalloped_pot_every_edge_rounded
                     geometry.shell_scalloped_pot_scaled PROPERTIES TIMEOUT 300)
