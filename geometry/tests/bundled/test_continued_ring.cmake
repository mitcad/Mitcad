# SPDX-License-Identifier: MIT
# The rounding round a whole tilted rim continued as a wall's face is: not past
# its ends, over itself, where its surface closes and does not say so (W-355).
target_sources(test_geometry_chamfer PRIVATE tests/test_continued_ring.cpp)
add_test(NAME geometry.continued_ring COMMAND test_geometry_chamfer continued_ring)
set_tests_properties(geometry.continued_ring PROPERTIES TIMEOUT 60)
