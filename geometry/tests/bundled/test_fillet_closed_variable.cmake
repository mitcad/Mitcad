# SPDX-License-Identifier: MIT
# Variable radius fillets with mid radii round a closed chain, the radius
# law periodic (mitcad#2972): a cylinder's rim and the top loop of a block
# with rounded vertical edges from a start vertex; unequal start and end
# radii and a start vertex off the chain refused in words.
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_closed_variable.cpp)
add_test(NAME geometry.fillet_closed_variable COMMAND test_geometry_fillet_a_e fillet_closed_variable)
set_tests_properties(geometry.fillet_closed_variable PROPERTIES TIMEOUT 300)
