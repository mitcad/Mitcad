# SPDX-License-Identifier: MIT
# Two pipes of one plane joined, the branch ending on the first's axis,
# shelled 2 mm inside, Sharp, with the three ends open (GitHub #829,
# mitcad#2770): with equal sizes (the cylinders touching at two points of
# their crease, port patch 2770) and with a smaller branch, one valid wall
# with the bore connected, the outside as it was and the volume of the body
# less the same pipes 4 mm narrower.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_equal_pipes_joined.cpp)
add_test(NAME geometry.shell_equal_pipes_joined COMMAND test_geometry_loft_shell shell_equal_pipes_joined)
set_tests_properties(geometry.shell_equal_pipes_joined PROPERTIES TIMEOUT 300)
