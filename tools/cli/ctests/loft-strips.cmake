# SPDX-License-Identifier: MIT
# Lofts of thin curved strips with different numbers of edges
# (tests/loft_strips.json; GitHub mitcad/Mitcad#2037, mitcad#7369): three
# sections and two, previewed, committed and computed again, and the surface
# through the three.
add_test(NAME cli.loft_strips COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/loft_strips.json")
set_tests_properties(cli.loft_strips PROPERTIES TIMEOUT 100)
