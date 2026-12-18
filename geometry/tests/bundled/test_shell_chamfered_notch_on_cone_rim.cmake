# SPDX-License-Identifier: MIT
# A cone whose top's rim and a round notch on it are chamfered, shelled 48
# inside with Sharp corners and no face removed (mitcad#5337, the stress
# corpus's S4776 reduced): the short edge where the notch's bevel meets the
# cone's side runs backwards moved with the wall; the shell builds a valid
# hollow solid or refuses in words within a minute (before, it ran past two
# minutes).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_chamfered_notch_on_cone_rim.cpp)
add_test(NAME geometry.shell_chamfered_notch_on_cone_rim COMMAND test_geometry_loft_shell shell_chamfered_notch_on_cone_rim)
set_tests_properties(geometry.shell_chamfered_notch_on_cone_rim PROPERTIES TIMEOUT 300)
