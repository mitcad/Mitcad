# SPDX-License-Identifier: MIT
# A ball and a ring swept along an ellipse, joined, cut and intersected, and
# again while another thread meshes (mitcad#7741: a reported design ended
# MitCad in the merge after such a Join, its heap damaged); the ring as
# designs saved before MitCad 0.97 have it, its walls two faces each; and a drum
# whose side starts beside a knot, with a post (mitcad#8179).
target_sources(test_geometry_booleans PRIVATE tests/test_swept_ring_ball.cpp)
add_test(NAME geometry.swept_ring_ball COMMAND test_geometry_booleans swept_ring_ball)
set_tests_properties(geometry.swept_ring_ball PROPERTIES TIMEOUT 300)
# The three operations, and those beside a knot, under valgrind, on Linux where it is installed:
# the first write or read outside a block, or in one already freed, fails the
# test and is printed with the stacks that made it and the block. Values
# read before they are set and leaks are not looked for: neither damages the
# heap.
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  find_program(MITCAD_VALGRIND valgrind)
  if(MITCAD_VALGRIND)
    add_test(NAME geometry.swept_ring_ball_memory
      COMMAND "${MITCAD_VALGRIND}" --error-exitcode=99 --undef-value-errors=no --leak-check=no --num-callers=40
              "$<TARGET_FILE:test_geometry_booleans>" swept_ring_ball)
    set_tests_properties(geometry.swept_ring_ball_memory PROPERTIES TIMEOUT 900
      ENVIRONMENT "MITCAD_TEST_ONLY=join_cut_intersect")
  endif()
endif()
