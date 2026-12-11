# SPDX-License-Identifier: MIT
# A plate's underside chamfered where a ring cut by slots as wide as two
# bevels stands under it: the slots' bevels meet on their middle lines and
# the chamfer is built at its size, with the port's patch 4161
# (mitcad#4161).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_slot_bevels_meet.cpp)
add_test(NAME geometry.chamfer_slot_bevels_meet COMMAND test_geometry_chamfer chamfer_slot_bevels_meet)
set_tests_properties(geometry.chamfer_slot_bevels_meet PROPERTIES TIMEOUT 60)
