# SPDX-License-Identifier: MIT
# Variable radius fillets that narrow to a point where their start or end
# radius is zero (mitcad#3798, port patch 3798): 0 -> 1 -> 0 along a block's
# edge, round a cylinder's rim (one zero at the seam) and along an oval
# boss's half circle alone and with its whole rim; negative radii, no radius
# above zero, a zero mid radius, unequal ends round a closed chain and a law
# dipping below zero refused in words.
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_variable_zero_end.cpp)
add_test(NAME geometry.fillet_variable_zero_end COMMAND test_geometry_fillet_t_z fillet_variable_zero_end)
set_tests_properties(geometry.fillet_variable_zero_end PROPERTIES TIMEOUT 300)
