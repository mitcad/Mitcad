# SPDX-License-Identifier: MIT
# Closed shells of the stress corpus's commonest failing kinds, rebuilt here
# (mitcad#2968): a ball cut flat with a blind groove (one valid solid, the
# exact cavity) and half a torus with a ball hanging below its flat face
# (sharp joins: the ball left solid, the torus hollowed, mitcad#4369).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_stress_constructions.cpp)
add_test(NAME geometry.shell_stress_constructions COMMAND test_geometry_loft_shell shell_stress_constructions)
set_tests_properties(geometry.shell_stress_constructions PROPERTIES TIMEOUT 300)
