# SPDX-License-Identifier: MIT
# The shared union of a pipe branch, the main pipe and a collar whose face on
# the main pipe is a ring over the line where the pipe's surface closes: one
# valid solid, also where the face merge breaks it (mitcad#7449).
target_sources(test_geometry_booleans PRIVATE tests/test_union_ring_over_seam.cpp)
add_test(NAME geometry.union_ring_over_seam COMMAND test_geometry_booleans union_ring_over_seam)
