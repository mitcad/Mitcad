# SPDX-License-Identifier: MIT
# A drum with a ring of radial bores nearer to each other at their inner
# ends than twice the wall, shelled 2 mm inside with its bottom removed
# (mitcad#2968): a kernel wall whose tubes round the bores cross is refused
# (the points between neighbouring bores lie in it twice), and the cavity
# hollows the drum at its centre, the walls of neighbouring bores merged.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_open_bored_drum.cpp)
add_test(NAME geometry.shell_open_bored_drum COMMAND test_geometry_loft_shell shell_open_bored_drum)
set_tests_properties(geometry.shell_open_bored_drum PROPERTIES TIMEOUT 300)
