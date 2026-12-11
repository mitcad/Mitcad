# SPDX-License-Identifier: MIT
# A keyhole-shaped body (a head with a hole, both bottom edges bevelled to
# meet at z = 0, the rim and the top rounded) whose stem walls are rounded
# into the head with 1 (port patch 4265, mitcad#4265): the rounding's
# contact leaves each wall across its bottom edge short of the chain's end
# and the bottom cuts it there; one valid solid, the stored design's added
# volume, nothing below z = 0, every tolerance within 1e-3.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_keyhole_junction_end.cpp)
add_test(NAME geometry.fillet_keyhole_junction_end COMMAND test_geometry_fillet_f_n fillet_keyhole_junction_end)
set_tests_properties(geometry.fillet_keyhole_junction_end PROPERTIES TIMEOUT 600)
